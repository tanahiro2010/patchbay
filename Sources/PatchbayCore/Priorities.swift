import Foundation

public struct PanelOpacity: Codable, Equatable, Hashable, Sendable {
    public static let minOffset: Int32 = -32
    public static let maxOffset: Int32 = 31
    public static let min = PanelOpacity(offset: minOffset)
    public static let max = PanelOpacity(offset: maxOffset)

    public var offset: Int32

    public init(offset: Int32 = 0) {
        self.offset = Swift.min(Swift.max(offset, Self.minOffset), Self.maxOffset)
    }

    public static func baseline(dark: Bool) -> Int32 {
        dark ? 66 : 62
    }

    public static func fromPercent(_ percent: Int32, dark: Bool) -> PanelOpacity {
        let base = baseline(dark: dark)
        let diff = Int64(percent) - Int64(base)
        let clamped = Swift.min(Swift.max(diff, Int64(minOffset)), Int64(maxOffset))
        return PanelOpacity(offset: Int32(clamped))
    }

    public func percent(dark: Bool) -> Int32 {
        Self.baseline(dark: dark) + offset
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.singleValueContainer()
        let raw = try container.decode(Int32.self)
        self.init(offset: raw)
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.singleValueContainer()
        try container.encode(offset)
    }
}

public struct Priorities: Codable, Equatable, Sendable {
    public var autoUpdate: Bool
    public var automatic: Bool
    public var compactRows: Bool
    public var menuBarIcon: MenuBarIcon
    public var panelOpacityOffset: PanelOpacity
    public var skipClosedLidMic: Bool
    public var notifyInput: Bool
    public var notifyOutput: Bool
    public var stereoHFP: Bool
    public var bluetoothDisconnection: Bool
    public var hardwareKeys: Bool
    public var audioOpen: Bool
    public var displaysOpen: Bool
    public var output: [String]
    public var input: [String]
    public var hiddenInput: Set<String>
    public var hiddenOutput: Set<String>
    public var bluetoothInput: [String: String]
    public var bluetoothOutput: [String: String]

    public init(
        autoUpdate: Bool = true,
        automatic: Bool = false,
        compactRows: Bool = false,
        menuBarIcon: MenuBarIcon = .output,
        panelOpacityOffset: PanelOpacity = PanelOpacity(),
        skipClosedLidMic: Bool = false,
        notifyInput: Bool = true,
        notifyOutput: Bool = false,
        stereoHFP: Bool = false,
        bluetoothDisconnection: Bool = false,
        hardwareKeys: Bool = false,
        audioOpen: Bool = true,
        displaysOpen: Bool = false,
        output: [String] = [],
        input: [String] = [],
        hiddenInput: Set<String> = [],
        hiddenOutput: Set<String> = [],
        bluetoothInput: [String: String] = [:],
        bluetoothOutput: [String: String] = [:]
    ) {
        self.autoUpdate = autoUpdate
        self.automatic = automatic
        self.compactRows = compactRows
        self.menuBarIcon = menuBarIcon
        self.panelOpacityOffset = panelOpacityOffset
        self.skipClosedLidMic = skipClosedLidMic
        self.notifyInput = notifyInput
        self.notifyOutput = notifyOutput
        self.stereoHFP = stereoHFP
        self.bluetoothDisconnection = bluetoothDisconnection
        self.hardwareKeys = hardwareKeys
        self.audioOpen = audioOpen
        self.displaysOpen = displaysOpen
        self.output = output
        self.input = input
        self.hiddenInput = hiddenInput
        self.hiddenOutput = hiddenOutput
        self.bluetoothInput = bluetoothInput
        self.bluetoothOutput = bluetoothOutput
    }

    enum CodingKeys: String, CodingKey {
        case autoUpdate = "auto_update"
        case automatic
        case compactRows = "compact_rows"
        case menuBarIcon = "menu_bar_icon"
        case panelOpacityOffset = "panel_opacity_offset"
        case skipClosedLidMic = "skip_closed_lid_mic"
        case dimClosedLidMic = "dim_closed_lid_mic"
        case notifyInput = "notify_input"
        case notifyOutput = "notify_output"
        case stereoHFP = "stereo_hfp"
        case bluetoothDisconnection = "bluetooth_disconnection"
        case hardwareKeys = "hardware_keys"
        case audioOpen = "audio_open"
        case displaysOpen = "displays_open"
        case output
        case input
        case hiddenInput = "hidden_input"
        case hiddenOutput = "hidden_output"
        case bluetoothInput = "bluetooth_input"
        case bluetoothOutput = "bluetooth_output"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.autoUpdate = try c.decodeIfPresent(Bool.self, forKey: .autoUpdate) ?? true
        self.automatic = try c.decodeIfPresent(Bool.self, forKey: .automatic) ?? false
        self.compactRows = try c.decodeIfPresent(Bool.self, forKey: .compactRows) ?? false
        self.menuBarIcon = try c.decodeIfPresent(MenuBarIcon.self, forKey: .menuBarIcon) ?? .output
        self.panelOpacityOffset = try c.decodeIfPresent(PanelOpacity.self, forKey: .panelOpacityOffset) ?? PanelOpacity()
        let skip = try c.decodeIfPresent(Bool.self, forKey: .skipClosedLidMic)
        let legacyDim = try c.decodeIfPresent(Bool.self, forKey: .dimClosedLidMic)
        self.skipClosedLidMic = skip ?? legacyDim ?? false
        self.notifyInput = try c.decodeIfPresent(Bool.self, forKey: .notifyInput) ?? true
        self.notifyOutput = try c.decodeIfPresent(Bool.self, forKey: .notifyOutput) ?? false
        self.stereoHFP = try c.decodeIfPresent(Bool.self, forKey: .stereoHFP) ?? false
        self.bluetoothDisconnection = try c.decodeIfPresent(Bool.self, forKey: .bluetoothDisconnection) ?? false
        self.hardwareKeys = try c.decodeIfPresent(Bool.self, forKey: .hardwareKeys) ?? false
        self.audioOpen = try c.decodeIfPresent(Bool.self, forKey: .audioOpen) ?? true
        self.displaysOpen = try c.decodeIfPresent(Bool.self, forKey: .displaysOpen) ?? false
        self.output = try c.decodeIfPresent([String].self, forKey: .output) ?? []
        self.input = try c.decodeIfPresent([String].self, forKey: .input) ?? []
        self.hiddenInput = Set(try c.decodeIfPresent([String].self, forKey: .hiddenInput) ?? [])
        self.hiddenOutput = Set(try c.decodeIfPresent([String].self, forKey: .hiddenOutput) ?? [])
        self.bluetoothInput = try c.decodeIfPresent([String: String].self, forKey: .bluetoothInput) ?? [:]
        self.bluetoothOutput = try c.decodeIfPresent([String: String].self, forKey: .bluetoothOutput) ?? [:]
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(autoUpdate, forKey: .autoUpdate)
        try c.encode(automatic, forKey: .automatic)
        try c.encode(compactRows, forKey: .compactRows)
        try c.encode(menuBarIcon, forKey: .menuBarIcon)
        try c.encode(panelOpacityOffset, forKey: .panelOpacityOffset)
        try c.encode(skipClosedLidMic, forKey: .skipClosedLidMic)
        try c.encode(notifyInput, forKey: .notifyInput)
        try c.encode(notifyOutput, forKey: .notifyOutput)
        try c.encode(stereoHFP, forKey: .stereoHFP)
        try c.encode(bluetoothDisconnection, forKey: .bluetoothDisconnection)
        try c.encode(hardwareKeys, forKey: .hardwareKeys)
        try c.encode(audioOpen, forKey: .audioOpen)
        try c.encode(displaysOpen, forKey: .displaysOpen)
        try c.encode(output, forKey: .output)
        try c.encode(input, forKey: .input)
        try c.encode(hiddenInput.sorted(), forKey: .hiddenInput)
        try c.encode(hiddenOutput.sorted(), forKey: .hiddenOutput)
        try c.encode(bluetoothInput, forKey: .bluetoothInput)
        try c.encode(bluetoothOutput, forKey: .bluetoothOutput)
    }

    public func sort(_ devices: inout [Device]) {
        let outputRanks = buildRanks(output)
        let inputRanks = buildRanks(input)
        devices.sort { a, b in
            if a.direction.rank != b.direction.rank {
                return a.direction.rank < b.direction.rank
            }
            let ranks = a.direction == .output ? outputRanks : inputRanks
            let ra = ranks[priorityUID(a.uid)]
            let rb = ranks[priorityUID(b.uid)]
            switch (ra, rb) {
            case let (ia?, ib?):
                if ia != ib { return ia < ib }
            case (_?, nil):
                return true
            case (nil, _?):
                return false
            case (nil, nil):
                break
            }
            let la = a.name.lowercased()
            let lb = b.name.lowercased()
            if la != lb { return la < lb }
            if a.name != b.name { return a.name < b.name }
            if a.uid != b.uid { return a.uid < b.uid }
            return a.id < b.id
        }
    }

    public func isHidden(_ device: Device) -> Bool {
        let target = priorityUID(device.uid)
        let set = device.direction == .input ? hiddenInput : hiddenOutput
        return set.contains { priorityUID($0) == target }
    }

    public mutating func toggleHidden(_ device: Device) {
        let target = priorityUID(device.uid)
        if device.direction == .input {
            let before = hiddenInput.count
            hiddenInput = hiddenInput.filter { priorityUID($0) != target }
            if hiddenInput.count == before { hiddenInput.insert(target) }
        } else {
            let before = hiddenOutput.count
            hiddenOutput = hiddenOutput.filter { priorityUID($0) != target }
            if hiddenOutput.count == before { hiddenOutput.insert(target) }
        }
    }

    public mutating func setHidden(_ device: Device, hide: Bool) {
        if isHidden(device) != hide {
            toggleHidden(device)
        }
    }

    public mutating func rememberBluetooth(_ devices: [Device]) -> Bool {
        var changed = false
        for device in devices where device.bluetooth && device.available {
            let uid = priorityUID(device.uid)
            if device.direction == .input {
                if bluetoothInput[uid] != device.name {
                    bluetoothInput[uid] = device.name
                    changed = true
                }
            } else {
                if bluetoothOutput[uid] != device.name {
                    bluetoothOutput[uid] = device.name
                    changed = true
                }
            }
        }
        return changed
    }

    public func disconnectedBluetooth(devices: [Device], paired: [BluetoothDevice]) -> [Device] {
        var offline: [Device] = []
        var seen = Set(devices.map { DirectionUID(direction: $0.direction, uid: priorityUID($0.uid)) })
        let coreAudioUIDs = Set(devices.map { priorityUID($0.uid) })
        for bt in paired {
            let uid = "Bluetooth:\(bt.address)"
            if bt.connected && coreAudioUIDs.contains(uid) { continue }
            for direction in [Direction.input, Direction.output] {
                let supported = direction == .input ? bt.hasInput : bt.hasOutput
                let known = direction == .input ? bluetoothInput : bluetoothOutput
                let remembered = known.first { priorityUID($0.key) == uid }?.value
                let key = DirectionUID(direction: direction, uid: uid)
                if (supported || remembered != nil) && seen.insert(key).inserted {
                    let name = (remembered != nil && bt.name == bt.address) ? remembered! : bt.name
                    offline.append(Device(
                        id: 0,
                        uid: uid,
                        name: name,
                        direction: direction,
                        active: false,
                        available: false,
                        canBeDefault: false,
                        bluetooth: true,
                        builtIn: false,
                        supportsStereoHFP: false
                    ))
                }
            }
        }
        return offline
    }

    public mutating func moveGroup(
        devices: [Device],
        direction: Direction,
        affectedUIDs: [String],
        towardsEnd: Bool
    ) {
        var affectedOrder = uniquePriorityUIDs(affectedUIDs)
        guard affectedOrder.count >= 2 else { return }
        let connectedOrder = uniquePriorityUIDs(
            devices.filter { $0.direction == direction }.map(\.uid)
        )
        var order = direction == .output ? output : input
        order = rememberConnectedOrder(existing: order, connectedOrder: connectedOrder)
        if towardsEnd {
            let first = affectedOrder.removeFirst()
            affectedOrder.append(first)
        } else {
            let last = affectedOrder.removeLast()
            affectedOrder.insert(last, at: 0)
        }
        order = rememberConnectedOrder(existing: order, connectedOrder: affectedOrder)
        if direction == .output {
            output = order
        } else {
            input = order
        }
    }
}

private struct DirectionUID: Hashable {
    var direction: Direction
    var uid: String
}

private func buildRanks(_ order: [String]) -> [String: Int] {
    var ranks: [String: Int] = [:]
    for (idx, uid) in order.enumerated() {
        let p = priorityUID(uid)
        if ranks[p] == nil { ranks[p] = idx }
    }
    return ranks
}

private func uniquePriorityUIDs(_ uids: [String]) -> [String] {
    var seen: Set<String> = []
    var result: [String] = []
    for raw in uids {
        let p = priorityUID(raw)
        if seen.insert(p).inserted { result.append(p) }
    }
    return result
}

private func rememberConnectedOrder(existing: [String], connectedOrder: [String]) -> [String] {
    guard !connectedOrder.isEmpty else { return existing }
    let connectedSet = Set(connectedOrder)
    var nextConnected = 0
    var seen: Set<String> = []
    var updated: [String] = []
    updated.reserveCapacity(max(existing.count, connectedOrder.count))
    for raw in existing {
        let uid = priorityUID(raw)
        guard seen.insert(uid).inserted else { continue }
        if connectedSet.contains(uid) {
            if nextConnected < connectedOrder.count {
                updated.append(connectedOrder[nextConnected])
                nextConnected += 1
            }
        } else {
            updated.append(uid)
        }
    }
    while nextConnected < connectedOrder.count {
        updated.append(connectedOrder[nextConnected])
        nextConnected += 1
    }
    return updated
}

public func priorityUID(_ uid: String) -> String {
    if let address = addressFromAudioUID(uid) {
        return "Bluetooth:\(address)"
    }
    return uid
}

public func deviceKey(_ device: Device) -> String {
    "device-\(device.direction.label)-\(priorityUID(device.uid))"
}

public enum PriorityFile: Sendable {
    case inMemory
    case ready(URL)
    case unavailable(String)
    case loadFailed(path: URL, error: String)
    case recovered(URL)

    public static func load(url: URL?) -> (PriorityFile, Priorities) {
        guard let url else {
            return (.unavailable("Could not locate the settings directory"), Priorities())
        }
        guard FileManager.default.fileExists(atPath: url.path) else {
            return (.ready(url), Priorities())
        }
        do {
            let data = try Data(contentsOf: url)
            let priorities = try JSONDecoder().decode(Priorities.self, from: data)
            return (.ready(url), priorities)
        } catch {
            return (.loadFailed(path: url, error: "Could not read audio priorities: \(error.localizedDescription)"), Priorities())
        }
    }

    public var loadError: String? {
        switch self {
        case .loadFailed(_, let error), .unavailable(let error): error
        case .inMemory, .ready, .recovered: nil
        }
    }

    public var allowsAutomaticSave: Bool {
        switch self {
        case .ready, .inMemory: true
        case .unavailable, .loadFailed, .recovered: false
        }
    }

    public mutating func save(_ priorities: Priorities) throws {
        switch self {
        case .inMemory:
            return
        case .unavailable(let error):
            throw NSError(domain: "Patchbay", code: 1, userInfo: [NSLocalizedDescriptionKey: error])
        case .ready(let url), .recovered(let url):
            try writeAtomic(priorities, to: url, preserveOriginal: false)
        case .loadFailed(let url, _):
            try writeAtomic(priorities, to: url, preserveOriginal: true)
            self = .recovered(url)
        }
    }

    private func writeAtomic(_ priorities: Priorities, to url: URL, preserveOriginal: Bool) throws {
        let dir = url.deletingLastPathComponent()
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
        let data = try encoder.encode(priorities)
        if preserveOriginal && FileManager.default.fileExists(atPath: url.path) {
            for n in 1...1000 {
                let backup = url.appendingPathExtension("bad-\(n)")
                if !FileManager.default.fileExists(atPath: backup.path) {
                    try? FileManager.default.copyItem(at: url, to: backup)
                    break
                }
            }
        }
        try data.write(to: url, options: .atomic)
    }
}
