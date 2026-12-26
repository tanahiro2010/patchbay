import ColorSync
import CoreGraphics
import Darwin
import Foundation
import IOKit
import IOKit.graphics
import IOKit.pwr_mgt
import PatchbayCore

private struct DisplayServicesBridge: @unchecked Sendable {
    typealias GetFn = @convention(c) (CGDirectDisplayID, UnsafeMutablePointer<Float>) -> Int32
    typealias SetFn = @convention(c) (CGDirectDisplayID, Float) -> Int32
    typealias CanFn = @convention(c) (CGDirectDisplayID) -> Bool

    let getBrightness: GetFn?
    let setBrightness: SetFn?
    let canChange: CanFn?

    static let shared: DisplayServicesBridge = {
        guard let handle = dlopen("/System/Library/PrivateFrameworks/DisplayServices.framework/DisplayServices", RTLD_LAZY) else {
            return DisplayServicesBridge(getBrightness: nil, setBrightness: nil, canChange: nil)
        }
        let g = dlsym(handle, "DisplayServicesGetBrightness").map { unsafeBitCast($0, to: GetFn.self) }
        let s = dlsym(handle, "DisplayServicesSetBrightness").map { unsafeBitCast($0, to: SetFn.self) }
        let c = dlsym(handle, "DisplayServicesCanChangeBrightness").map { unsafeBitCast($0, to: CanFn.self) }
        return DisplayServicesBridge(getBrightness: g, setBrightness: s, canChange: c)
    }()
}

@_silgen_name("CGDisplayIOServicePort")
private func cgDisplayIOServicePort(_ display: CGDirectDisplayID) -> io_service_t

private struct RememberedDDCLevel: Codable {
    var volume: Float?
    var muted: Bool?
    var muteReadable: Bool = false

    enum CodingKeys: String, CodingKey {
        case volume
        case muted
        case muteReadable = "mute_readable"
    }
}

public final class DisplayBackendMac: DisplayBackend, @unchecked Sendable {
    private let ddcLock = NSLock()
    private var maxima: [String: Int32] = [:]
    private var remembered: [String: RememberedDDCLevel] = [:]
    private var rememberedURL: URL?
    private var lidPort: IONotificationPortRef?
    private var lidNotif: io_object_t = 0
    private var onDisplayChange: (@Sendable (Bool) -> Void)?
    private var onLidChange: (@Sendable () -> Void)?

    public init(ddcAudioURL: URL? = nil) {
        self.rememberedURL = ddcAudioURL
        if let url = ddcAudioURL, let data = try? Data(contentsOf: url),
           let loaded = try? JSONDecoder().decode([String: RememberedDDCLevel].self, from: data) {
            self.remembered = loaded
        }
    }

    public func startWatching(
        onDisplayChange: @escaping @Sendable (Bool) -> Void,
        onLidChange: @escaping @Sendable () -> Void
    ) {
        self.onDisplayChange = onDisplayChange
        self.onLidChange = onLidChange
        let ctx = Unmanaged.passUnretained(self).toOpaque()
        CGDisplayRegisterReconfigurationCallback({ _, flags, userInfo in
            guard let userInfo else { return }
            let me = Unmanaged<DisplayBackendMac>.fromOpaque(userInfo).takeUnretainedValue()
            me.onDisplayChange?(flags.contains(.beginConfigurationFlag))
        }, ctx)

        let service = IOServiceGetMatchingService(kIOMainPortDefault, IOServiceMatching("IOPMrootDomain"))
        if service != 0 {
            if let port = IONotificationPortCreate(kIOMainPortDefault) {
                lidPort = port
                let src = IONotificationPortGetRunLoopSource(port).takeUnretainedValue()
                CFRunLoopAddSource(CFRunLoopGetMain(), src, .commonModes)
                IOServiceAddInterestNotification(port, service, kIOGeneralInterest, { refcon, _, msgType, _ in
                    guard msgType == 0xE000_0280, let refcon else { return }
                    let me = Unmanaged<DisplayBackendMac>.fromOpaque(refcon).takeUnretainedValue()
                    me.onLidChange?()
                }, ctx, &lidNotif)
            }
            IOObjectRelease(service)
        }
    }

    public func lidIsClosed() -> Bool {
        let service = IOServiceGetMatchingService(kIOMainPortDefault, IOServiceMatching("IOPMrootDomain"))
        guard service != 0 else { return false }
        defer { IOObjectRelease(service) }
        guard let prop = IORegistryEntryCreateCFProperty(service, "AppleClamshellState" as CFString, kCFAllocatorDefault, 0)?.takeRetainedValue() else {
            return false
        }
        return (prop as? Bool) ?? false
    }

    public func displays() -> [Display] {
        var result: [Display] = []
        var seen: Set<String> = []
        let closed = lidIsClosed()
        for did in onlineDisplayIDs() where CGDisplayIsBuiltin(did) != 0 {
            if let uuid = displayUUID(did) { seen.insert(uuid) }
            if !closed && CGDisplayIsActive(did) != 0 {
                result.append(Display(uuid: "\(PatchbayConstants.builtinPrefix)\(did)", name: displayName(did)))
            }
        }
        for d in listDDCDisplays() where seen.insert(d.uuid.uppercased()).inserted {
            result.append(d)
        }
        return result
    }

    public func screens() -> [Screen] {
        let ddc = listDDCDisplays()
        let main = CGMainDisplayID()
        var list: [Screen] = onlineDisplayIDs().compactMap { did in
            guard CGDisplayIsActive(did) != 0 else { return nil }
            if CGDisplayIsInMirrorSet(did) != 0 && CGDisplayMirrorsDisplay(did) != kCGNullDirectDisplay {
                return nil
            }
            guard let uuid = displayUUID(did) else { return nil }
            let screen = Screen(id: did, uuid: uuid, name: "", builtin: CGDisplayIsBuiltin(did) != 0)
            let name = ddc.first(where: { screen.owns($0) })?.name ?? displayName(did)
            return Screen(id: did, uuid: uuid, name: name, builtin: screen.builtin)
        }
        disambiguateNames(&list)
        list.sort { a, b in
            if a.builtin != b.builtin { return a.builtin }
            if (a.id == main) != (b.id == main) { return a.id == main }
            return a.name < b.name
        }
        return list
    }

    public func screenModes(id: UInt32) -> ModeList {
        let opts = [kCGDisplayShowDuplicateLowResolutionModes: kCFBooleanTrue] as CFDictionary
        guard let raw = CGDisplayCopyAllDisplayModes(id, opts) as? [CGDisplayMode] else { return ModeList() }
        let cur = CGDisplayCopyDisplayMode(id).map(modeInfo)
        return buildModeList(raw.map(modeInfo), current: cur)
    }

    public func setScreenMode(id: UInt32, uuid: String, resolution: Resolution) throws -> ModeTarget {
        guard displayUUID(id)?.caseInsensitiveCompare(uuid) == .orderedSame else {
            throw "Display changed; try again"
        }
        let opts = [kCGDisplayShowDuplicateLowResolutionModes: kCFBooleanTrue] as CFDictionary
        guard let raw = CGDisplayCopyAllDisplayModes(id, opts) as? [CGDisplayMode] else {
            throw "Couldn't list display resolutions"
        }
        let infos = raw.map(modeInfo)
        let cur = CGDisplayCopyDisplayMode(id).map(modeInfo)
        guard let pickedInfo = findMode(infos, resolution: resolution, current: cur),
              let pickedIdx = infos.firstIndex(of: pickedInfo) else {
            throw "That resolution is no longer available"
        }
        if let cur, pickedInfo.resolution == cur.resolution && pickedInfo.refreshMHz == cur.refreshMHz {
            return ModeTarget(cur)
        }
        var cfg: CGDisplayConfigRef?
        let beginStatus = CGBeginDisplayConfiguration(&cfg)
        guard beginStatus == .success, let cfg else { throw cgError(beginStatus.rawValue) }
        let confStatus = CGConfigureDisplayWithDisplayMode(cfg, id, raw[pickedIdx], nil)
        if confStatus != .success {
            CGCancelDisplayConfiguration(cfg)
            throw cgError(confStatus.rawValue)
        }
        let doneStatus = CGCompleteDisplayConfiguration(cfg, .permanently)
        if doneStatus != .success { throw cgError(doneStatus.rawValue) }
        if let after = CGDisplayCopyDisplayMode(id).map(modeInfo), after.resolution == resolution {
            return ModeTarget(after)
        }
        throw "macOS kept the previous resolution"
    }

    public func brightness(for display: Display) -> Float? {
        if let did = builtinID(display) {
            guard !lidIsClosed(), let fn = DisplayServicesBridge.shared.getBrightness else { return nil }
            var val: Float = 0
            return (fn(did, &val) == 0 && val.isFinite && (0...1).contains(val)) ? val : nil
        }
        guard let curStr = runM1DDC(["display", display.uuid, "get", "luminance"]),
              let cur = Int32(curStr.trimmingCharacters(in: .whitespacesAndNewlines)),
              let mx = ddcMaximum(display.uuid, control: "luminance"),
              mx > 0, cur >= 0, cur <= mx else {
            return nil
        }
        return Float(cur) / Float(mx)
    }

    public func setBrightness(for display: Display, value raw: Float) throws {
        guard raw.isFinite, (0...1).contains(raw) else { throw "Display level must be between 0 and 1" }
        if let did = builtinID(display) {
            guard !lidIsClosed() else { throw "Built-in display is no longer active" }
            guard let fn = DisplayServicesBridge.shared.setBrightness else {
                throw "DisplayServices brightness is unavailable"
            }
            let st = fn(did, raw)
            if st != 0 { throw "DisplayServices rejected brightness (\(st))" }
            return
        }
        guard let mx = ddcMaximum(display.uuid, control: "luminance"), mx > 0 else {
            throw "m1ddc could not read brightness range"
        }
        let scaled = Int32(roundf(raw * Float(mx)))
        guard runM1DDC(["display", display.uuid, "set", "luminance", "\(scaled)"]) != nil else {
            invalidateMax(display.uuid, control: "luminance")
            throw "m1ddc could not complete the display command"
        }
    }

    public func ddcControls(audioName: String) -> Controls {
        guard let display = matchAudioDisplay(audioName) else { return Controls() }
        let uuid = display.uuid.uppercased()
        var vol: Control<Float> = .unavailable
        if let mx = ddcMaximum(display.uuid, control: "volume"), mx > 0 {
            let readVal: Float? = runM1DDC(["display", display.uuid, "get", "volume"])
                .flatMap { Int32($0.trimmingCharacters(in: .whitespacesAndNewlines)) }
                .flatMap { ($0 >= 0 && $0 <= mx) ? Float($0) / Float(mx) : nil }
            let effective = updateRememberedVolume(uuid, value: readVal)
            vol = .available(effective)
        }
        var mute: Control<Bool> = .unavailable
        if let ms = runM1DDC(["display", display.uuid, "get", "mute"]) {
            let t = ms.trimmingCharacters(in: .whitespacesAndNewlines)
            if t == "1" || t == "on" {
                recordRememberedMute(uuid, muted: true)
            } else if t == "2" || t == "off" {
                recordRememberedMute(uuid, muted: false)
            }
            mute = rememberedMute(uuid)
        }
        return Controls(volume: vol, muted: mute)
    }

    public func ddcSetVolume(audioName: String, value raw: Float) throws {
        guard let display = matchAudioDisplay(audioName) else {
            throw "No DDC monitor matches this audio output"
        }
        guard let mx = ddcMaximum(display.uuid, control: "volume"), mx > 0 else {
            throw "Display volume is unavailable"
        }
        let clamped = min(max(raw, 0), 1)
        let scaled = Int32(roundf(clamped * Float(mx)))
        guard runM1DDC(["display", display.uuid, "set", "volume", "\(scaled)"]) != nil else {
            invalidateMax(display.uuid, control: "volume")
            throw "m1ddc could not set monitor volume"
        }
        _ = updateRememberedVolume(display.uuid.uppercased(), value: Float(scaled) / Float(mx))
    }

    public func ddcSetMuted(audioName: String, muted: Bool) throws {
        guard let display = matchAudioDisplay(audioName) else {
            throw "No DDC monitor matches this audio output"
        }
        guard runM1DDC(["display", display.uuid, "set", "mute", muted ? "on" : "off"]) != nil else {
            throw "m1ddc could not set monitor mute"
        }
        recordRememberedMute(display.uuid.uppercased(), muted: muted)
    }

    public func ddcDisplayIDs() -> [(UInt32, Display)] {
        let external = listDDCDisplays()
        let candidates: [(UInt32, String)] = onlineDisplayIDs().compactMap { did in
            guard CGDisplayIsBuiltin(did) == 0, CGDisplayIsActive(did) != 0 else { return nil }
            if let can = DisplayServicesBridge.shared.canChange, can(did) { return nil }
            guard let uuid = displayUUID(did) else { return nil }
            return (did, uuid)
        }
        return candidates.compactMap { did, uuid in
            let matches = external.filter { $0.uuid.caseInsensitiveCompare(uuid) == .orderedSame }
            guard matches.count == 1 else { return nil }
            return (did, matches[0])
        }
    }

    private func onlineDisplayIDs() -> [CGDirectDisplayID] {
        var ids = [CGDirectDisplayID](repeating: 0, count: 32)
        var count: UInt32 = 0
        guard CGGetOnlineDisplayList(32, &ids, &count) == .success else { return [] }
        return Array(ids.prefix(Int(min(count, 32))))
    }

    private func displayUUID(_ did: CGDirectDisplayID) -> String? {
        guard let uuid = CGDisplayCreateUUIDFromDisplayID(did)?.takeRetainedValue() else { return nil }
        return (CFUUIDCreateString(nil, uuid) as String).uppercased()
    }

    private func displayName(_ did: CGDirectDisplayID) -> String {
        let port = cgDisplayIOServicePort(did)
        if port != 0,
           let dict = IODisplayCreateInfoDictionary(port, UInt32(kIODisplayOnlyPreferredName))?.takeRetainedValue() as? [String: Any],
           let prod = dict["DisplayProductName"] {
            if let str = prod as? String { return str }
            if let map = prod as? [String: String], let first = map.values.first { return first }
        }
        return CGDisplayIsBuiltin(did) != 0 ? "Built-in Display" : "Display"
    }

    private func modeInfo(_ m: CGDisplayMode) -> ModeInfo {
        ModeInfo(
            id: m.ioDisplayModeID,
            resolution: Resolution(
                width: UInt32(m.width),
                height: UInt32(m.height),
                pixelWidth: UInt32(m.pixelWidth),
                pixelHeight: UInt32(m.pixelHeight)
            ),
            refreshMHz: UInt32((m.refreshRate * 1000.0).rounded()),
            flags: m.ioFlags,
            desktop: m.isUsableForDesktopGUI()
        )
    }

    private func builtinID(_ display: Display) -> CGDirectDisplayID? {
        guard display.uuid.hasPrefix(PatchbayConstants.builtinPrefix) else { return nil }
        return UInt32(display.uuid.dropFirst(PatchbayConstants.builtinPrefix.count))
    }

    private func cgError(_ code: Int32) -> String {
        switch code {
        case 1001: "macOS rejected that resolution"
        case 1004: "Display is busy (full screen or captured)"
        default: "Couldn't change resolution (CoreGraphics error \(code))"
        }
    }

    private func disambiguateNames(_ screens: inout [Screen]) {
        screens.sort { ($0.uuid, $0.id) < ($1.uuid, $1.id) }
        var used = Set(screens.map(\.name))
        var seen: Set<String> = []
        for i in screens.indices {
            if seen.insert(screens[i].name).inserted { continue }
            var suffix = 2
            while true {
                let candidate = "\(screens[i].name) \(suffix)"
                if used.insert(candidate).inserted {
                    screens[i].name = candidate
                    break
                }
                suffix += 1
            }
        }
    }

    private func matchAudioDisplay(_ audioName: String) -> Display? {
        let trimmed = audioName.trimmingCharacters(in: .whitespacesAndNewlines)
        let stripped: String
        if trimmed.hasSuffix(" (HDMI)") {
            stripped = String(trimmed.dropLast(" (HDMI)".count))
        } else if trimmed.hasSuffix(" (DisplayPort)") {
            stripped = String(trimmed.dropLast(" (DisplayPort)".count))
        } else {
            stripped = trimmed
        }
        let matches = listDDCDisplays().filter {
            $0.name.caseInsensitiveCompare(trimmed) == .orderedSame
                || $0.name.caseInsensitiveCompare(stripped) == .orderedSame
        }
        return matches.count == 1 ? matches[0] : nil
    }

    private func listDDCDisplays() -> [Display] {
        guard let output = runM1DDC(["display", "list"]) else { return [] }
        return output.split(whereSeparator: \.isNewline).compactMap { rawLine in
            let line = rawLine.trimmingCharacters(in: .whitespaces)
            guard line.hasPrefix("["), let close = line.firstIndex(of: "]") else { return nil }
            let after = line[line.index(after: close)...].trimmingCharacters(in: .whitespaces)
            guard after.hasSuffix(")"), let sep = after.range(of: " (", options: .backwards) else { return nil }
            let name = after[..<sep.lowerBound].trimmingCharacters(in: .whitespaces)
            let uuid = after[sep.upperBound..<after.index(before: after.endIndex)].trimmingCharacters(in: .whitespaces)
            guard !name.isEmpty, name != "(null)", uuid.count == 36 else { return nil }
            return Display(uuid: uuid.uppercased(), name: name)
        }
    }

    private func ddcMaximum(_ uuid: String, control: String) -> Int32? {
        let key = "\(uuid.uppercased()):\(control)"
        ddcLock.lock()
        let cached = maxima[key]
        ddcLock.unlock()
        if let cached { return cached }
        guard let out = runM1DDC(["display", uuid, "max", control]),
              let mx = Int32(out.trimmingCharacters(in: .whitespacesAndNewlines)),
              mx > 0 else { return nil }
        ddcLock.lock()
        maxima[key] = mx
        ddcLock.unlock()
        return mx
    }

    private func invalidateMax(_ uuid: String, control: String) {
        ddcLock.lock()
        maxima.removeValue(forKey: "\(uuid.uppercased()):\(control)")
        ddcLock.unlock()
    }

    private func updateRememberedVolume(_ uuid: String, value: Float?) -> Float? {
        ddcLock.lock()
        defer { ddcLock.unlock() }
        var entry = remembered[uuid] ?? RememberedDDCLevel()
        if let value, entry.volume != value {
            entry.volume = value
            remembered[uuid] = entry
            saveRememberedLocked()
            return value
        }
        return entry.volume
    }

    private func recordRememberedMute(_ uuid: String, muted: Bool) {
        ddcLock.lock()
        defer { ddcLock.unlock() }
        var entry = remembered[uuid] ?? RememberedDDCLevel()
        let changed = !entry.muteReadable || entry.muted != muted
        entry.muteReadable = true
        entry.muted = muted
        remembered[uuid] = entry
        if changed { saveRememberedLocked() }
    }

    private func rememberedMute(_ uuid: String) -> Control<Bool> {
        ddcLock.lock()
        defer { ddcLock.unlock() }
        guard let entry = remembered[uuid], entry.muteReadable else { return .unavailable }
        return .available(entry.muted)
    }

    private func saveRememberedLocked() {
        guard let url = rememberedURL, let data = try? JSONEncoder().encode(remembered) else { return }
        try? FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try? data.write(to: url, options: .atomic)
    }

    private func findM1DDC() -> URL? {
        if let env = ProcessInfo.processInfo.environment["PATCHBAY_M1DDC"],
           FileManager.default.isExecutableFile(atPath: env) {
            return URL(fileURLWithPath: env)
        }
        let exe = URL(fileURLWithPath: CommandLine.arguments[0]).resolvingSymlinksInPath()
        let macOS = exe.deletingLastPathComponent()
        if macOS.path.hasSuffix("Contents/MacOS") {
            let helper = macOS.deletingLastPathComponent().appendingPathComponent("Helpers/m1ddc")
            if FileManager.default.isExecutableFile(atPath: helper.path) { return helper }
        }
        for path in ["/opt/homebrew/bin/m1ddc", "/usr/local/bin/m1ddc"] {
            if FileManager.default.isExecutableFile(atPath: path) { return URL(fileURLWithPath: path) }
        }
        return nil
    }

    private func runM1DDC(_ args: [String]) -> String? {
        ddcLock.lock()
        defer { ddcLock.unlock() }
        guard let exe = findM1DDC() else { return nil }
        let proc = Process()
        proc.executableURL = exe
        proc.arguments = args
        let pipe = Pipe()
        proc.standardOutput = pipe
        proc.standardError = FileHandle.nullDevice
        proc.standardInput = FileHandle.nullDevice
        do {
            try proc.run()
            let data = pipe.fileHandleForReading.readDataToEndOfFile()
            proc.waitUntilExit()
            guard proc.terminationStatus == 0 else { return nil }
            return String(data: data, encoding: .utf8)
        } catch {
            return nil
        }
    }
}
