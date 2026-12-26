import Foundation

public enum PatchbayConstants {
    public static let title = "Patchbay"
    public static let bundleID = "com.ryoppippi.patchbay"
    public static let builtinPrefix = "builtin:"
    public static let fallbackVersion = "1.1.2"
}

public enum Direction: String, Codable, Hashable, Sendable, CaseIterable {
    case input
    case output

    public var label: String {
        switch self {
        case .input: "Input"
        case .output: "Output"
        }
    }

    public var rank: UInt8 {
        switch self {
        case .input: 0
        case .output: 1
        }
    }
}

public struct Device: Equatable, Hashable, Sendable {
    public var id: UInt32
    public var uid: String
    public var name: String
    public var direction: Direction
    public var active: Bool
    public var available: Bool
    public var canBeDefault: Bool
    public var bluetooth: Bool
    public var builtIn: Bool
    public var supportsStereoHFP: Bool

    public init(
        id: UInt32 = 0,
        uid: String = "",
        name: String = "",
        direction: Direction = .output,
        active: Bool = false,
        available: Bool = true,
        canBeDefault: Bool = true,
        bluetooth: Bool = false,
        builtIn: Bool = false,
        supportsStereoHFP: Bool = false
    ) {
        self.id = id
        self.uid = uid
        self.name = name
        self.direction = direction
        self.active = active
        self.available = available
        self.canBeDefault = canBeDefault
        self.bluetooth = bluetooth
        self.builtIn = builtIn
        self.supportsStereoHFP = supportsStereoHFP
    }
}

public struct ActiveRoute: Equatable, Hashable, Sendable {
    public var id: UInt32
    public var name: String
    public var direction: Direction

    public init(id: UInt32, name: String, direction: Direction) {
        self.id = id
        self.name = name
        self.direction = direction
    }
}

public enum Control<T: Equatable & Sendable>: Equatable, Sendable {
    case unavailable
    case unknown
    case known(T)

    public static func available(_ value: T?) -> Control<T> {
        if let value { .known(value) } else { .unknown }
    }

    public var isAvailable: Bool {
        if case .unavailable = self { return false }
        return true
    }

    public var value: T? {
        if case .known(let value) = self { return value }
        return nil
    }
}

public struct Controls: Equatable, Sendable {
    public var volume: Control<Float>
    public var muted: Control<Bool>

    public init(volume: Control<Float> = .unavailable, muted: Control<Bool> = .unavailable) {
        self.volume = volume
        self.muted = muted
    }
}

public struct ClickPoint: Equatable, Sendable {
    public var x: Double
    public var y: Double

    public init(x: Double, y: Double) {
        self.x = x
        self.y = y
    }
}

public struct BluetoothDevice: Equatable, Hashable, Sendable {
    public var name: String
    public var address: String
    public var connected: Bool
    public var hasOutput: Bool
    public var hasInput: Bool

    public init(name: String, address: String, connected: Bool, hasOutput: Bool, hasInput: Bool) {
        self.name = name
        self.address = address
        self.connected = connected
        self.hasOutput = hasOutput
        self.hasInput = hasInput
    }
}

public enum AirPodsStatus: Equatable, Sendable {
    case disabled
    case unavailable
    case waitingForPlaybackPause
    case waitingForMicrophonePause
    case armed
    case stabilizing
    case active

    public var label: String {
        switch self {
        case .disabled: "Disabled"
        case .unavailable: "Connected output does not offer Stereo HFP"
        case .waitingForPlaybackPause: "Waiting for playback pause"
        case .waitingForMicrophonePause: "Waiting for microphone to pause"
        case .armed: "Waiting for AirPods microphone"
        case .stabilizing: "Stabilising AirPods audio"
        case .active: "48 kHz Stereo HFP"
        }
    }
}

public enum LoginItemStatus: Equatable, Sendable {
    case notRegistered
    case enabled
    case requiresApproval
}

public struct Appearance: Equatable, Sendable {
    public var dark: Bool
    public var reducedTransparency: Bool
    public var reducedMotion: Bool
    public var increasedContrast: Bool
    public var doubleClickInterval: Double

    public init(
        dark: Bool = true,
        reducedTransparency: Bool = false,
        reducedMotion: Bool = false,
        increasedContrast: Bool = false,
        doubleClickInterval: Double = 0.5
    ) {
        self.dark = dark
        self.reducedTransparency = reducedTransparency
        self.reducedMotion = reducedMotion
        self.increasedContrast = increasedContrast
        self.doubleClickInterval = doubleClickInterval
    }
}

public struct Display: Equatable, Hashable, Sendable {
    public var uuid: String
    public var name: String

    public init(uuid: String, name: String) {
        self.uuid = uuid
        self.name = name
    }
}

public struct Screen: Equatable, Hashable, Sendable {
    public var id: UInt32
    public var uuid: String
    public var name: String
    public var builtin: Bool

    public init(id: UInt32, uuid: String, name: String, builtin: Bool) {
        self.id = id
        self.uuid = uuid
        self.name = name
        self.builtin = builtin
    }

    public func owns(_ display: Display) -> Bool {
        uuid.caseInsensitiveCompare(display.uuid) == .orderedSame
            || display.uuid == "\(PatchbayConstants.builtinPrefix)\(id)"
    }
}

public enum DisplayModeFlags {
    public static let valid: UInt32 = 0x1
    public static let safe: UInt32 = 0x2
    public static let defaultMode: UInt32 = 0x4
    public static let requiresPan: UInt32 = 0x20
    public static let interlaced: UInt32 = 0x40
    public static let neverShow: UInt32 = 0x80
    public static let stretched: UInt32 = 0x800
    public static let television: UInt32 = 0x10_0000
    public static let native: UInt32 = 0x200_0000
}

public struct Resolution: Equatable, Hashable, Comparable, Sendable {
    public var width: UInt32
    public var height: UInt32
    public var pixelWidth: UInt32
    public var pixelHeight: UInt32

    public init(width: UInt32, height: UInt32, pixelWidth: UInt32, pixelHeight: UInt32) {
        self.width = width
        self.height = height
        self.pixelWidth = pixelWidth
        self.pixelHeight = pixelHeight
    }

    public var isHiDPI: Bool {
        UInt64(width) * 2 == UInt64(pixelWidth) && UInt64(height) * 2 == UInt64(pixelHeight)
    }

    public var isOneX: Bool {
        width == pixelWidth && height == pixelHeight
    }

    public var id: String {
        "\(width)x\(height)@\(pixelWidth)x\(pixelHeight)"
    }

    public var label: String {
        "\(width) × \(height)"
    }

    public static func < (lhs: Resolution, rhs: Resolution) -> Bool {
        if lhs.width != rhs.width { return lhs.width < rhs.width }
        if lhs.height != rhs.height { return lhs.height < rhs.height }
        if lhs.pixelWidth != rhs.pixelWidth { return lhs.pixelWidth < rhs.pixelWidth }
        return lhs.pixelHeight < rhs.pixelHeight
    }

    public static func parse(_ id: String) -> Resolution? {
        let parts = id.split(separator: "@", maxSplits: 1, omittingEmptySubsequences: false)
        guard parts.count == 2 else { return nil }
        func parsePair(_ s: Substring) -> (UInt32, UInt32)? {
            let dims = s.split(separator: "x", maxSplits: 1, omittingEmptySubsequences: false)
            guard dims.count == 2 else { return nil }
            func parsePos(_ v: Substring) -> UInt32? {
                guard !v.isEmpty, v.allSatisfy({ $0.isASCII && $0.isNumber }), let n = UInt32(v), n > 0 else {
                    return nil
                }
                return n
            }
            guard let w = parsePos(dims[0]), let h = parsePos(dims[1]) else { return nil }
            return (w, h)
        }
        guard let logical = parsePair(parts[0]), let pixels = parsePair(parts[1]) else { return nil }
        return Resolution(width: logical.0, height: logical.1, pixelWidth: pixels.0, pixelHeight: pixels.1)
    }
}

public struct ModeInfo: Equatable, Hashable, Sendable {
    public var id: Int32
    public var resolution: Resolution
    public var refreshMHz: UInt32
    public var flags: UInt32
    public var desktop: Bool

    public init(id: Int32, resolution: Resolution, refreshMHz: UInt32, flags: UInt32, desktop: Bool) {
        self.id = id
        self.resolution = resolution
        self.refreshMHz = refreshMHz
        self.flags = flags
        self.desktop = desktop
    }
}

public struct ModeTarget: Equatable, Hashable, Sendable {
    public var resolution: Resolution
    public var refreshMHz: UInt32
    public var id: Int32

    public init(resolution: Resolution, refreshMHz: UInt32, id: Int32) {
        self.resolution = resolution
        self.refreshMHz = refreshMHz
        self.id = id
    }

    public init(_ info: ModeInfo) {
        self.resolution = info.resolution
        self.refreshMHz = info.refreshMHz
        self.id = info.id
    }
}

public struct ModeChoice: Equatable, Hashable, Sendable {
    public var target: ModeTarget
    public var isDefault: Bool
    public var isNative: Bool
    public var isLowResolution: Bool
    public var isCurrent: Bool

    public init(
        target: ModeTarget,
        isDefault: Bool = false,
        isNative: Bool = false,
        isLowResolution: Bool = false,
        isCurrent: Bool = false
    ) {
        self.target = target
        self.isDefault = isDefault
        self.isNative = isNative
        self.isLowResolution = isLowResolution
        self.isCurrent = isCurrent
    }

    public var title: String {
        let base = target.resolution.label
        if isDefault { return "\(base) — Default" }
        if isNative { return "\(base) — Native" }
        if isLowResolution { return "\(base) — Low Resolution" }
        return base
    }
}

public struct ModeList: Equatable, Hashable, Sendable {
    public var choices: [ModeChoice]
    public var current: ModeTarget?

    public init(choices: [ModeChoice] = [], current: ModeTarget? = nil) {
        self.choices = choices
        self.current = current
    }

    public func withCurrent(_ target: ModeTarget) -> ModeList {
        var next = self
        next.current = target
        for i in next.choices.indices {
            let match = next.choices[i].target.resolution == target.resolution
            next.choices[i].isCurrent = match
            if match {
                next.choices[i].target = target
            }
        }
        return next
    }

    public var currentChoice: ModeChoice? {
        choices.first { $0.isCurrent }
    }
}

private struct CuratedModes {
    var modes: [ModeInfo] = []
    var nativePixels: (UInt32, UInt32) = (0, 0)
    var hidpi = false
    var restoredCurrent = false
}

private func curateModes(_ modes: [ModeInfo], current: ModeInfo?) -> CuratedModes {
    let required = DisplayModeFlags.valid | DisplayModeFlags.safe
    let forbidden = DisplayModeFlags.neverShow
        | DisplayModeFlags.interlaced
        | DisplayModeFlags.television
        | DisplayModeFlags.stretched
        | DisplayModeFlags.requiresPan
    var kept = modes.filter {
        $0.desktop && ($0.flags & required) == required && ($0.flags & forbidden) == 0
    }
    guard let best = kept.max(by: { a, b in
        let aNative = (a.flags & DisplayModeFlags.native) != 0
        let bNative = (b.flags & DisplayModeFlags.native) != 0
        if aNative != bNative { return !aNative && bNative }
        let aArea = UInt64(a.resolution.pixelWidth) * UInt64(a.resolution.pixelHeight)
        let bArea = UInt64(b.resolution.pixelWidth) * UInt64(b.resolution.pixelHeight)
        return aArea < bArea
    }) else {
        return CuratedModes()
    }
    let native = (best.resolution.pixelWidth, best.resolution.pixelHeight)
    kept.removeAll { mode in
        let actual = UInt64(mode.resolution.pixelWidth) * UInt64(native.1)
        let expected = UInt64(mode.resolution.pixelHeight) * UInt64(native.0)
        let diff = actual >= expected ? actual - expected : expected - actual
        return diff * 100 > expected
    }
    let hidpi = kept.contains { $0.resolution.isHiDPI }
    if hidpi {
        kept.removeAll { mode in
            let r = mode.resolution
            return !(r.isHiDPI || (r.isOneX && r.pixelWidth == native.0 && r.pixelHeight == native.1))
        }
    }
    var restoredCurrent = false
    if let current, !kept.contains(current) {
        kept.append(current)
        restoredCurrent = true
    }
    return CuratedModes(modes: kept, nativePixels: native, hidpi: hidpi, restoredCurrent: restoredCurrent)
}

private func representativeMode(_ modes: [ModeInfo], current: ModeInfo?) -> ModeInfo? {
    modes.min { a, b in
        func key(_ m: ModeInfo) -> (UInt32, UInt32, Int, Int, Int32) {
            let diff: UInt32
            if let current {
                let d = m.refreshMHz >= current.refreshMHz
                    ? m.refreshMHz - current.refreshMHz
                    : current.refreshMHz - m.refreshMHz
                diff = d <= 500 ? d : UInt32.max
            } else {
                diff = UInt32.max
            }
            return (
                diff,
                UInt32.max - m.refreshMHz,
                (m.flags & DisplayModeFlags.defaultMode) == 0 ? 1 : 0,
                current.map { $0.id != m.id ? 1 : 0 } ?? 1,
                m.id
            )
        }
        return key(a) < key(b)
    }
}

public func buildModeList(_ modes: [ModeInfo], current: ModeInfo?) -> ModeList {
    let curated = curateModes(modes, current: current)
    var groups: [Resolution: [ModeInfo]] = [:]
    for m in curated.modes {
        groups[m.resolution, default: []].append(m)
    }
    let sortedResolutions = groups.keys.sorted()
    let choices: [ModeChoice] = sortedResolutions.compactMap { res in
        guard let group = groups[res], let rep = representativeMode(group, current: current) else {
            return nil
        }
        let isCurrent = current?.resolution == res
        let isNative = curated.hidpi && res.isOneX
            && res.pixelWidth == curated.nativePixels.0
            && res.pixelHeight == curated.nativePixels.1
        let isLowRes = curated.hidpi && curated.restoredCurrent && isCurrent && res.isOneX
            && (res.pixelWidth != curated.nativePixels.0 || res.pixelHeight != curated.nativePixels.1)
        return ModeChoice(
            target: ModeTarget(rep),
            isDefault: group.contains { ($0.flags & DisplayModeFlags.defaultMode) != 0 },
            isNative: isNative,
            isLowResolution: isLowRes,
            isCurrent: isCurrent
        )
    }
    return ModeList(choices: choices, current: current.map(ModeTarget.init))
}

public func findMode(_ modes: [ModeInfo], resolution: Resolution, current: ModeInfo?) -> ModeInfo? {
    let curated = curateModes(modes, current: current)
    let group = curated.modes.filter { $0.resolution == resolution }
    return representativeMode(group, current: current)
}

public func refreshLabel(_ mhz: UInt32) -> String {
    if mhz == 0 { return "Variable" }
    let whole = mhz / 1000
    let frac = mhz % 1000
    if frac == 0 { return "\(whole) Hz" }
    var text = String(format: "%03u", frac)
    while text.last == "0" { text.removeLast() }
    return "\(whole).\(text) Hz"
}

public func fixtureUltrawideModes() -> ModeList {
    let base = DisplayModeFlags.valid | DisplayModeFlags.safe
    let modes: [ModeInfo] = [
        ModeInfo(id: 1, resolution: Resolution(width: 2560, height: 1067, pixelWidth: 5120, pixelHeight: 2134), refreshMHz: 120_000, flags: base, desktop: true),
        ModeInfo(id: 2, resolution: Resolution(width: 3072, height: 1280, pixelWidth: 6144, pixelHeight: 2560), refreshMHz: 120_000, flags: base | DisplayModeFlags.defaultMode, desktop: true),
        ModeInfo(id: 3, resolution: Resolution(width: 3360, height: 1400, pixelWidth: 6720, pixelHeight: 2800), refreshMHz: 120_000, flags: base, desktop: true),
        ModeInfo(id: 4, resolution: Resolution(width: 3840, height: 1600, pixelWidth: 7680, pixelHeight: 3200), refreshMHz: 120_000, flags: base, desktop: true),
        ModeInfo(id: 5, resolution: Resolution(width: 6144, height: 2560, pixelWidth: 6144, pixelHeight: 2560), refreshMHz: 120_000, flags: base | DisplayModeFlags.native, desktop: true)
    ]
    return buildModeList(modes, current: modes[1])
}

public func fixtureDeskModes() -> ModeList {
    let base = DisplayModeFlags.valid | DisplayModeFlags.safe
    let modes: [ModeInfo] = [
        ModeInfo(id: 10, resolution: Resolution(width: 1920, height: 1080, pixelWidth: 3840, pixelHeight: 2160), refreshMHz: 60_000, flags: base | DisplayModeFlags.defaultMode, desktop: true),
        ModeInfo(id: 11, resolution: Resolution(width: 2560, height: 1440, pixelWidth: 5120, pixelHeight: 2880), refreshMHz: 60_000, flags: base, desktop: true),
        ModeInfo(id: 12, resolution: Resolution(width: 3840, height: 2160, pixelWidth: 3840, pixelHeight: 2160), refreshMHz: 60_000, flags: base | DisplayModeFlags.native, desktop: true)
    ]
    return buildModeList(modes, current: modes[1])
}

private func hexValue(_ b: UInt8) -> UInt8? {
    switch b {
    case 0x30...0x39: b - 0x30
    case 0x61...0x66: b - 0x61 + 10
    case 0x41...0x46: b - 0x41 + 10
    default: nil
    }
}

private func isASCIIAlnum(_ b: UInt8) -> Bool {
    (b >= 0x30 && b <= 0x39) || (b >= 0x41 && b <= 0x5A) || (b >= 0x61 && b <= 0x7A)
}

public func canonicalAddress(_ value: String) -> String? {
    let bytes = Array(value.utf8)
    let sepCount = bytes.filter { $0 == 0x2D || $0 == 0x3A }.count
    guard (bytes.count == 12 && sepCount == 0) || (bytes.count == 17 && sepCount == 5) else {
        return nil
    }
    var octets: [UInt8] = []
    octets.reserveCapacity(6)
    var index = 0
    for octetIndex in 0..<6 {
        guard index + 1 < bytes.count,
              let hi = hexValue(bytes[index]),
              let lo = hexValue(bytes[index + 1]) else {
            return nil
        }
        octets.append((hi << 4) | lo)
        index += 2
        if octetIndex != 5 {
            guard index < bytes.count else { return nil }
            let sep = bytes[index]
            if sep == 0x2D || sep == 0x3A {
                index += 1
            } else if hexValue(sep) == nil {
                return nil
            }
        }
    }
    guard index == bytes.count else { return nil }
    return octets.map { String(format: "%02X", $0) }.joined(separator: "-")
}

public func addressFromAudioUID(_ uid: String) -> String? {
    let trimmed = uid.trimmingCharacters(in: .whitespacesAndNewlines)
    if let colon = trimmed.lastIndex(of: ":") {
        let addrPart = String(trimmed[..<colon])
        let dirPart = String(trimmed[trimmed.index(after: colon)...])
        if dirPart.caseInsensitiveCompare("input") == .orderedSame
            || dirPart.caseInsensitiveCompare("output") == .orderedSame,
           let canonical = canonicalAddress(addrPart) {
            return canonical
        }
    }
    guard trimmed.lowercased().hasPrefix("bluetooth") else { return nil }
    let suffix = Array(trimmed.dropFirst("bluetooth".count).utf8)
    for length in [17, 12] {
        guard suffix.count >= length else { continue }
        for start in 0...(suffix.count - length) {
            let end = start + length
            if start > 0 && isASCIIAlnum(suffix[start - 1]) { continue }
            if end < suffix.count && isASCIIAlnum(suffix[end]) { continue }
            if let slice = String(bytes: suffix[start..<end], encoding: .utf8),
               let canonical = canonicalAddress(slice) {
                return canonical
            }
        }
    }
    return nil
}

public func formatVersionLabel(_ raw: String?) -> String {
    let trimmed = raw?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
    let v = trimmed.isEmpty ? PatchbayConstants.fallbackVersion : trimmed
    if let range = v.range(of: "-nightly") {
        let tail = v[range.upperBound...]
        let rev = tail.lastIndex(of: "+").map { tail[tail.index(after: $0)...] } ?? tail
        return "Nightly \(rev)"
    }
    return "Version \(v)"
}
