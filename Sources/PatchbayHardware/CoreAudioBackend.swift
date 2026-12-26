import AudioToolbox
import CoreAudio
import Foundation
import PatchbayCore

private func fourCC(_ s: String) -> UInt32 {
    var result: UInt32 = 0
    for b in s.utf8.prefix(4) {
        result = (result << 8) | UInt32(b)
    }
    return result
}

let kStereoHFPSupported = fourCC("shsp")
let kStereoHFPAllowed: UInt32 = 0x7368_616C
let kBluetoothFormat = fourCC("btfo")
let kCurrentProfile = fourCC("avcp")
let kA2DPProfile = fourCC("tacl")
let kStereoHFPProfile = fourCC("tsco")

private func scopeFor(_ direction: Direction) -> AudioObjectPropertyScope {
    direction == .output ? kAudioObjectPropertyScopeOutput : kAudioObjectPropertyScopeInput
}

func getAudioStringProperty(_ id: AudioObjectID, selector: AudioObjectPropertySelector) -> String? {
    var addr = AudioObjectPropertyAddress(
        mSelector: selector,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain
    )
    var ref: Unmanaged<CFString>?
    var size = UInt32(MemoryLayout<Unmanaged<CFString>?>.size)
    let status = AudioObjectGetPropertyData(id, &addr, 0, nil, &size, &ref)
    guard status == noErr, let cf = ref?.takeRetainedValue() else { return nil }
    return cf as String
}

func getAudioProperty<T>(
    _ id: AudioObjectID,
    selector: AudioObjectPropertySelector,
    scope: AudioObjectPropertyScope = kAudioObjectPropertyScopeGlobal,
    element: AudioObjectPropertyElement = kAudioObjectPropertyElementMain,
    defaultValue: T
) -> T? {
    var addr = AudioObjectPropertyAddress(mSelector: selector, mScope: scope, mElement: element)
    var value = defaultValue
    var size = UInt32(MemoryLayout<T>.size)
    let status = withUnsafeMutablePointer(to: &value) { ptr in
        AudioObjectGetPropertyData(id, &addr, 0, nil, &size, UnsafeMutableRawPointer(ptr))
    }
    return status == noErr ? value : nil
}

func getAudioArrayProperty<T>(
    _ id: AudioObjectID,
    selector: AudioObjectPropertySelector,
    scope: AudioObjectPropertyScope = kAudioObjectPropertyScopeGlobal
) -> [T]? {
    var addr = AudioObjectPropertyAddress(
        mSelector: selector,
        mScope: scope,
        mElement: kAudioObjectPropertyElementMain
    )
    var size: UInt32 = 0
    guard AudioObjectGetPropertyDataSize(id, &addr, 0, nil, &size) == noErr else { return nil }
    let count = Int(size) / MemoryLayout<T>.stride
    guard count > 0 else { return [] }
    let buffer = UnsafeMutablePointer<T>.allocate(capacity: count)
    defer { buffer.deallocate() }
    guard AudioObjectGetPropertyData(id, &addr, 0, nil, &size, buffer) == noErr else { return nil }
    return Array(UnsafeBufferPointer(start: buffer, count: count))
}

func isAudioPropertySettable(_ id: AudioObjectID, address: AudioObjectPropertyAddress) -> Bool {
    var addr = address
    guard AudioObjectHasProperty(id, &addr) else { return false }
    var settable: DarwinBoolean = false
    return AudioObjectIsPropertySettable(id, &addr, &settable) == noErr && settable.boolValue
}

func setAudioProperty<T>(_ id: AudioObjectID, address: AudioObjectPropertyAddress, value: T) -> OSStatus {
    var addr = address
    var v = value
    return withUnsafePointer(to: &v) { ptr in
        AudioObjectSetPropertyData(id, &addr, 0, nil, UInt32(MemoryLayout<T>.size), UnsafeRawPointer(ptr))
    }
}

func audioDeviceIsAlive(_ id: AudioObjectID) -> Bool {
    (getAudioProperty(id, selector: kAudioDevicePropertyDeviceIsAlive, defaultValue: UInt32(0)) ?? 0) != 0
}

func audioDeviceMatchesUID(_ id: AudioObjectID, uid: String) -> Bool {
    audioDeviceIsAlive(id) && getAudioStringProperty(id, selector: kAudioDevicePropertyDeviceUID) == uid
}

func audioDeviceHasStreams(_ id: AudioObjectID, scope: AudioObjectPropertyScope) -> Bool {
    var addr = AudioObjectPropertyAddress(
        mSelector: kAudioDevicePropertyStreams,
        mScope: scope,
        mElement: kAudioObjectPropertyElementMain
    )
    var size: UInt32 = 0
    return AudioObjectGetPropertyDataSize(id, &addr, 0, nil, &size) == noErr
        && Int(size) >= MemoryLayout<AudioObjectID>.size
}

func audioDeviceCanBeDefault(_ id: AudioObjectID, scope: AudioObjectPropertyScope) -> Bool {
    (getAudioProperty(id, selector: kAudioDevicePropertyDeviceCanBeDefaultDevice, scope: scope, defaultValue: UInt32(0)) ?? 0) != 0
}

func writableVolumeAddresses(_ id: AudioObjectID, scope: AudioObjectPropertyScope) -> [AudioObjectPropertyAddress] {
    if scope == kAudioObjectPropertyScopeOutput {
        let vm = AudioObjectPropertyAddress(
            mSelector: kAudioHardwareServiceDeviceProperty_VirtualMainVolume,
            mScope: scope,
            mElement: kAudioObjectPropertyElementMain
        )
        if isAudioPropertySettable(id, address: vm) { return [vm] }
    }
    let main = AudioObjectPropertyAddress(
        mSelector: kAudioDevicePropertyVolumeScalar,
        mScope: scope,
        mElement: kAudioObjectPropertyElementMain
    )
    if isAudioPropertySettable(id, address: main) { return [main] }
    guard scope == kAudioObjectPropertyScopeOutput else { return [] }
    return [UInt32(1), UInt32(2)].compactMap { elem in
        let addr = AudioObjectPropertyAddress(mSelector: kAudioDevicePropertyVolumeScalar, mScope: scope, mElement: elem)
        return isAudioPropertySettable(id, address: addr) ? addr : nil
    }
}

func writableMuteElements(_ id: AudioObjectID, scope: AudioObjectPropertyScope) -> [AudioObjectPropertyElement] {
    let main = AudioObjectPropertyAddress(
        mSelector: kAudioDevicePropertyMute,
        mScope: scope,
        mElement: kAudioObjectPropertyElementMain
    )
    if isAudioPropertySettable(id, address: main) { return [kAudioObjectPropertyElementMain] }
    guard scope == kAudioObjectPropertyScopeOutput else { return [] }
    return [UInt32(1), UInt32(2)].filter { elem in
        let addr = AudioObjectPropertyAddress(mSelector: kAudioDevicePropertyMute, mScope: scope, mElement: elem)
        return isAudioPropertySettable(id, address: addr)
    }
}

public final class CoreAudioBackend: AudioBackend, @unchecked Sendable {
    private let airpods = AirPodsStereoHFP()
    private let listenerQueue = DispatchQueue(label: "com.ryoppippi.patchbay.coreaudio")
    private var listenerBlocks: [(AudioObjectPropertyAddress, AudioObjectPropertyListenerBlock)] = []

    public init() {}

    public func startWatching(onChange: @escaping @Sendable () -> Void) {
        stopWatching()
        let selectors: [AudioObjectPropertySelector] = [
            kAudioHardwarePropertyDevices,
            kAudioHardwarePropertyDefaultOutputDevice,
            kAudioHardwarePropertyDefaultInputDevice
        ]
        for sel in selectors {
            var addr = AudioObjectPropertyAddress(
                mSelector: sel,
                mScope: kAudioObjectPropertyScopeGlobal,
                mElement: kAudioObjectPropertyElementMain
            )
            let block: AudioObjectPropertyListenerBlock = { _, _ in onChange() }
            if AudioObjectAddPropertyListenerBlock(AudioObjectID(kAudioObjectSystemObject), &addr, listenerQueue, block) == noErr {
                listenerBlocks.append((addr, block))
            }
        }
    }

    public func stopWatching() {
        for (addr, block) in listenerBlocks {
            var a = addr
            AudioObjectRemovePropertyListenerBlock(AudioObjectID(kAudioObjectSystemObject), &a, listenerQueue, block)
        }
        listenerBlocks.removeAll()
    }

    public func defaultDeviceID(_ direction: Direction) -> UInt32? {
        let sel = direction == .output
            ? kAudioHardwarePropertyDefaultOutputDevice
            : kAudioHardwarePropertyDefaultInputDevice
        guard let id = getAudioProperty(AudioObjectID(kAudioObjectSystemObject), selector: sel, defaultValue: AudioObjectID(0)),
              id != 0 else {
            return nil
        }
        return id
    }

    public func devices() throws -> [Device] {
        guard let ids: [AudioObjectID] = getAudioArrayProperty(
            AudioObjectID(kAudioObjectSystemObject),
            selector: kAudioHardwarePropertyDevices
        ) else {
            throw "Could not query CoreAudio devices"
        }
        let defaultInput = defaultDeviceID(.input)
        let defaultOutput = defaultDeviceID(.output)
        var result: [Device] = []
        for id in ids {
            guard audioDeviceIsAlive(id),
                  let name = getAudioStringProperty(id, selector: kAudioObjectPropertyName),
                  let uid = getAudioStringProperty(id, selector: kAudioDevicePropertyDeviceUID) else {
                continue
            }
            let transport = getAudioProperty(id, selector: kAudioDevicePropertyTransportType, defaultValue: UInt32(0)) ?? 0
            let isBT = transport == kAudioDeviceTransportTypeBluetooth
                || transport == kAudioDeviceTransportTypeBluetoothLE
                || addressFromAudioUID(uid) != nil
            let builtIn = transport == kAudioDeviceTransportTypeBuiltIn
            for dir in [Direction.output, Direction.input] {
                let scope = scopeFor(dir)
                guard audioDeviceHasStreams(id, scope: scope) else { continue }
                let supportsHFP = dir == .output
                    && (getAudioProperty(id, selector: kStereoHFPSupported, defaultValue: UInt32(0)) ?? 0) == 1
                result.append(Device(
                    id: id,
                    uid: uid,
                    name: name,
                    direction: dir,
                    active: dir == .output ? (id == defaultOutput) : (id == defaultInput),
                    available: true,
                    canBeDefault: audioDeviceCanBeDefault(id, scope: scope),
                    bluetooth: isBT,
                    builtIn: builtIn,
                    supportsStereoHFP: supportsHFP
                ))
            }
        }
        return result.filter { audioDeviceIsAlive($0.id) }
    }

    public func selectDefault(_ device: Device) throws {
        guard audioDeviceMatchesUID(device.id, uid: device.uid) else {
            throw "\(device.name) is no longer available"
        }
        let scope = scopeFor(device.direction)
        guard audioDeviceHasStreams(device.id, scope: scope), audioDeviceCanBeDefault(device.id, scope: scope) else {
            throw "\(device.name) cannot be the default \(device.direction.label)"
        }
        if defaultDeviceID(device.direction) == device.id { return }
        let sel = device.direction == .output
            ? kAudioHardwarePropertyDefaultOutputDevice
            : kAudioHardwarePropertyDefaultInputDevice
        let addr = AudioObjectPropertyAddress(mSelector: sel, mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain)
        let status = setAudioProperty(AudioObjectID(kAudioObjectSystemObject), address: addr, value: device.id)
        if status != noErr { throw "CoreAudio returned status \(status)" }
    }

    public func nativeControls(for device: Device) -> Controls {
        guard audioDeviceMatchesUID(device.id, uid: device.uid) else { return Controls() }
        let scope = scopeFor(device.direction)
        let vAddrs = writableVolumeAddresses(device.id, scope: scope)
        var volume: Control<Float> = .unavailable
        if !vAddrs.isEmpty {
            let vals = vAddrs.compactMap { addr -> Float? in
                guard let v = getAudioProperty(device.id, selector: addr.mSelector, scope: addr.mScope, element: addr.mElement, defaultValue: Float(0)),
                      v.isFinite, (0...1).contains(v) else { return nil }
                return v
            }
            if vals.count == vAddrs.count {
                volume = .known(vals.reduce(0, +) / Float(vals.count))
            }
        }
        let mElems = writableMuteElements(device.id, scope: scope)
        var muted: Control<Bool> = .unavailable
        if !mElems.isEmpty {
            let vals = mElems.compactMap { elem -> Bool? in
                guard let v = getAudioProperty(device.id, selector: kAudioDevicePropertyMute, scope: scope, element: elem, defaultValue: UInt32(0)) else {
                    return nil
                }
                return v != 0
            }
            if vals.count == mElems.count {
                muted = .known(vals.allSatisfy { $0 })
            }
        }
        return Controls(volume: volume, muted: muted)
    }

    public func setVolume(for device: Device, value raw: Float) throws {
        guard raw.isFinite, (0...1).contains(raw) else { throw "Volume must be between 0 and 1" }
        guard audioDeviceMatchesUID(device.id, uid: device.uid) else {
            throw "\(device.name) is no longer available"
        }
        let value: Float = (device.direction == .output && raw < 0.005) ? 0 : raw
        let scope = scopeFor(device.direction)
        let addrs = writableVolumeAddresses(device.id, scope: scope)
        guard !addrs.isEmpty else { throw "\(device.name) volume control cannot be changed" }
        for addr in addrs {
            let status = setAudioProperty(device.id, address: addr, value: value)
            if status != noErr { throw "CoreAudio returned status \(status)" }
        }
        if device.direction == .output {
            let target: UInt32 = value < 0.005 ? 1 : 0
            for elem in writableMuteElements(device.id, scope: scope) {
                let ma = AudioObjectPropertyAddress(mSelector: kAudioDevicePropertyMute, mScope: scope, mElement: elem)
                _ = setAudioProperty(device.id, address: ma, value: target)
            }
        }
    }

    public func setMuted(for device: Device, muted: Bool) throws {
        guard audioDeviceMatchesUID(device.id, uid: device.uid) else {
            throw "\(device.name) is no longer available"
        }
        let scope = scopeFor(device.direction)
        let elems = writableMuteElements(device.id, scope: scope)
        guard !elems.isEmpty else { throw "\(device.name) mute control cannot be changed" }
        let val: UInt32 = muted ? 1 : 0
        for elem in elems {
            let ma = AudioObjectPropertyAddress(mSelector: kAudioDevicePropertyMute, mScope: scope, mElement: elem)
            let status = setAudioProperty(device.id, address: ma, value: val)
            if status != noErr { throw "CoreAudio returned status \(status)" }
        }
    }

    public func activeRoutes(input: Bool, output: Bool) throws -> [ActiveRoute] {
        guard input || output else { return [] }
        guard let procs: [AudioObjectID] = getAudioArrayProperty(
            AudioObjectID(kAudioObjectSystemObject),
            selector: kAudioHardwarePropertyProcessObjectList
        ) else {
            return []
        }
        var seen: [ActiveRoute] = []
        var keys: Set<String> = []
        for pid in procs {
            for (enabled, dir, sel) in [
                (input, Direction.input, kAudioProcessPropertyIsRunningInput),
                (output, Direction.output, kAudioProcessPropertyIsRunningOutput)
            ] where enabled {
                guard (getAudioProperty(pid, selector: sel, defaultValue: UInt32(0)) ?? 0) != 0 else { continue }
                guard let dids: [AudioObjectID] = getAudioArrayProperty(
                    pid,
                    selector: kAudioProcessPropertyDevices,
                    scope: scopeFor(dir)
                ) else { continue }
                for did in dids {
                    guard let name = getAudioStringProperty(did, selector: kAudioObjectPropertyName) else { continue }
                    let key = "\(did):\(dir.rawValue)"
                    if keys.insert(key).inserted {
                        seen.append(ActiveRoute(id: did, name: name, direction: dir))
                    }
                }
            }
        }
        return seen.sorted { a, b in
            if a.direction.rank != b.direction.rank { return a.direction.rank < b.direction.rank }
            if a.name != b.name { return a.name < b.name }
            return a.id < b.id
        }
    }

    public func stepAirPods(enabled: Bool) -> (UInt32, String)? {
        airpods.step(enabled: enabled)
    }

    public func macosControlsVolume(_ device: Device) -> Bool {
        guard device.direction == .output, audioDeviceMatchesUID(device.id, uid: device.uid) else { return true }
        return !writableVolumeAddresses(device.id, scope: kAudioObjectPropertyScopeOutput).isEmpty
    }
}
