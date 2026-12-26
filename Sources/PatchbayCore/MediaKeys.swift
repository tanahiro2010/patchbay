import Foundation

public let mediaKeyTapError = "Couldn't watch the hardware keys"
public let initialDDCVolume: Float = 0.0

public enum KeyAccess: Equatable, Sendable {
    case off
    case needed
    case active
    case failed(String)
}

public enum MediaKey: Int, CaseIterable, Equatable, Hashable, Sendable {
    case volumeUp = 0
    case volumeDown = 1
    case mute = 2
    case brightnessUp = 3
    case brightnessDown = 4

    public var isBrightness: Bool {
        self == .brightnessUp || self == .brightnessDown
    }
}

public enum KeyPhase: Equatable, Sendable {
    case down
    case `repeat`
    case up
}

public enum KeyStep: Equatable, Sendable {
    case coarse
    case fine
}

public func decodeMediaKey(subtype: Int16, data1: Int) -> (MediaKey, KeyPhase)? {
    guard subtype == 8 else { return nil }
    let key: MediaKey
    switch (data1 >> 16) & 0xFFFF {
    case 0: key = .volumeUp
    case 1: key = .volumeDown
    case 2: key = .brightnessUp
    case 3: key = .brightnessDown
    case 7: key = .mute
    default: return nil
    }
    let phase: KeyPhase
    switch (data1 >> 8) & 0xFF {
    case 0xA where (data1 & 1) != 0: phase = .repeat
    case 0xA: phase = .down
    case 0xB: phase = .up
    default: return nil
    }
    return (key, phase)
}

public func mediaKeyModifiers(_ flags: UInt64) -> KeyStep? {
    let shift: UInt64 = 0x2_0000
    let control: UInt64 = 0x4_0000
    let option: UInt64 = 0x8_0000
    let command: UInt64 = 0x10_0000
    if (flags & (command | control)) != 0 { return nil }
    switch flags & (option | shift) {
    case option: return nil
    case option | shift: return .fine
    default: return .coarse
    }
}

public struct MediaKeyGate: Equatable, Sendable {
    public var volume: UInt32?
    public var mute: Bool
    public var displays: [UInt32]
    public var mainDisplay: UInt32

    public init(volume: UInt32? = nil, mute: Bool = false, displays: [UInt32] = [], mainDisplay: UInt32 = 0) {
        self.volume = volume
        self.mute = mute
        self.displays = displays
        self.mainDisplay = mainDisplay
    }

    public static func audio(device: UInt32, volume: Control<Float>, muted: Control<Bool>) -> MediaKeyGate {
        let vol = volume.isAvailable ? device : nil
        return MediaKeyGate(volume: vol, mute: vol != nil && muted.isAvailable)
    }
}

public enum MediaKeyAction: Equatable, Hashable, Sendable {
    case volume(device: UInt32, up: Bool, step: KeyStep)
    case toggleMute(device: UInt32)
    case brightness(display: UInt32, up: Bool, step: KeyStep)
}

public enum MediaKeyVerdict: Equatable, Sendable {
    case pass
    case swallow
    case act(MediaKeyAction)
}

public struct MediaKeyLatch: Sendable {
    private var slots: [MediaKeyAction?] = Array(repeating: nil, count: 5)

    public init() {}

    public mutating func pass(_ key: MediaKey) {
        slots[key.rawValue] = nil
    }

    public mutating func decide(
        key: MediaKey,
        phase: KeyPhase,
        step: KeyStep?,
        cursorDisplay: UInt32?,
        gate: MediaKeyGate?,
        reconfiguring: Bool
    ) -> MediaKeyVerdict {
        let idx = key.rawValue
        switch phase {
        case .up:
            let had = slots[idx] != nil
            slots[idx] = nil
            return had ? .swallow : .pass
        case .repeat:
            switch slots[idx] {
            case .toggleMute: return .swallow
            case let action?: return .act(action)
            case nil: return .pass
            }
        case .down:
            break
        }
        var next: MediaKeyAction?
        if let gate, let step {
            switch key {
            case .volumeUp, .volumeDown:
                if let dev = gate.volume {
                    next = .volume(device: dev, up: key == .volumeUp, step: step)
                }
            case .mute:
                if let dev = gate.volume, gate.mute {
                    next = .toggleMute(device: dev)
                }
            case .brightnessUp, .brightnessDown:
                let disp = cursorDisplay ?? gate.mainDisplay
                if !reconfiguring && gate.displays.contains(disp) {
                    next = .brightness(display: disp, up: key == .brightnessUp, step: step)
                }
            }
        }
        slots[idx] = next
        return next.map(MediaKeyVerdict.act) ?? .pass
    }
}

public func nextLevel(_ level: Float, up: Bool, step: KeyStep) -> Float {
    let next: Float
    switch (step, up) {
    case (.coarse, true): next = (floor(level * 16.0 + 0.25) + 1.0) / 16.0
    case (.coarse, false): next = (ceil(level * 16.0 - 0.25) - 1.0) / 16.0
    case (.fine, true): next = level + 1.0 / 64.0
    case (.fine, false): next = level - 1.0 / 64.0
    }
    return Swift.min(Swift.max(next, 0.0), 1.0)
}

public enum MediaKeyOutcome: Equatable, Sendable {
    case volume(device: UInt32, uid: String, volume: Float?, muted: Bool?)
    case brightness(uuid: String, level: Float)
    case failed(brightness: Bool, message: String)
}

public struct AudioSteps: Equatable, Sendable {
    public var volume: [(Bool, KeyStep)] = []
    public var toggleMute = false

    public init(volume: [(Bool, KeyStep)] = [], toggleMute: Bool = false) {
        self.volume = volume
        self.toggleMute = toggleMute
    }

    public static func == (lhs: AudioSteps, rhs: AudioSteps) -> Bool {
        lhs.toggleMute == rhs.toggleMute
            && lhs.volume.count == rhs.volume.count
            && zip(lhs.volume, rhs.volume).allSatisfy { $0.0 == $1.0 && $0.1 == $1.1 }
    }

    public func mutedAfter(_ muted: Bool) -> Bool {
        (volume.isEmpty && muted) != toggleMute
    }
}

public struct MediaKeyBatch: Sendable {
    public var audio: [UInt32: AudioSteps] = [:]
    public var brightness: [UInt32: [(Bool, KeyStep)]] = [:]

    public init() {}
}

public func foldMediaKeys(_ actions: [MediaKeyAction]) -> MediaKeyBatch {
    var batch = MediaKeyBatch()
    for action in actions {
        switch action {
        case .volume(let device, let up, let step):
            var entry = batch.audio[device] ?? AudioSteps()
            entry.volume.append((up, step))
            entry.toggleMute = false
            batch.audio[device] = entry
        case .toggleMute(let device):
            var entry = batch.audio[device] ?? AudioSteps()
            entry.toggleMute.toggle()
            batch.audio[device] = entry
        case .brightness(let display, let up, let step):
            batch.brightness[display, default: []].append((up, step))
        }
    }
    batch.audio = batch.audio.filter { !$0.value.volume.isEmpty || $0.value.toggleMute }
    return batch
}

public func steppedLevel(_ level: Float, steps: [(Bool, KeyStep)]) -> Float {
    steps.reduce(level) { acc, step in nextLevel(acc, up: step.0, step: step.1) }
}

public func steppedVolume(_ volume: Float?, steps: [(Bool, KeyStep)]) -> Float {
    steppedLevel(volume ?? initialDDCVolume, steps: steps)
}
