import Foundation

public enum RowState: Equatable, Sendable {
    case idle
    case inUse
    case disconnected
    case connecting
    case disconnecting
    case failed(BtAction, String)
    case lidClosed
}

public enum SettingMsg: Equatable, Sendable {
    case openAtLogin(Bool)
    case automatic
    case compactRows
    case inputAlert
    case outputAlert
    case bluetoothDisconnection
    case skipClosedLidMic
    case hardwareKeys
    case stereoHFP
    case shortcuts
    case menuBarIcon(MenuBarIcon)
    case panelOpacity(PanelOpacity)
}

public enum DisplayMsg: Equatable, Sendable {
    case select(String)
    case set(uuid: String, level: Float)
    case preview(uuid: String, level: Float)
    case finish(uuid: String, level: Float, original: Float, cancelled: Bool)
    case choose(uuid: String, resolution: Resolution)
}

public enum PickerAction: Equatable, Sendable {
    case savePriorities
    case selectDefault(Device)
    case setVolume(device: Device, value: Float)
    case setMuted(device: Device, muted: Bool)
    case connectBluetooth(address: String, request: BtRequest)
    case syncTray(TrayGlyph, String)
    case displayEffects([DisplayEffect])
    case setOpenAtLogin(Bool)
    case openLoginItems
    case setMediaKeys(wanted: Bool, prompt: Bool)
    case allowMediaKeys
    case syncAlerts(AlertFlags)
    case dismissWindow
    case showWindow(ClickPoint?)
    case repositionWindow
}

public enum PickerMsg: Equatable, Sendable {
    case dismiss
    case toggleAudio
    case toggleDisplays
    case toggleSettings
    case toggleVisibility
    case setting(SettingMsg)
    case previewOpacity(PanelOpacity?)
    case selectDevice(String)
    case clickRow(key: String, clicks: Int)
    case moveSelection(Int)
    case selectDirection(Direction)
    case reorderSelected(Int)
    case movePriority(key: String, delta: Int)
    case dragPriority(source: String, target: String?, finished: Bool)
    case chooseSelected
    case toggleMute(Direction)
    case setVolume(direction: Direction, value: Float)
    case adjustVolume(direction: Direction, delta: Float)
    case adjustBrightness(Float)
    case display(DisplayMsg)
    case toggleVisibilityFor(String)
    case toggleVisibilityGroup(String)
    case connectBluetooth(key: String, connect: Bool)
    case allowHardwareKeys
    case openLoginItems
    case cmdHeld(Bool)
    case tick(Double)
}

public struct PickerModel: Sendable {
    public static let panelWidth: CGFloat = 360
    public static let activityWidth: CGFloat = 310
    public static let fixtureSony = "08-00-27-10-20-30"

    public var version: String = "Version 1.0.0"
    public var devices: [Device] = []
    public var selected: Int = 0
    public var dropTarget: (key: String, after: Bool)?
    public var priorities = Priorities()
    public var previewOpacity: PanelOpacity?
    public var problem: String?
    public var priorityError: String?
    public var loginItemStatus: LoginItemStatus = .notRegistered
    public var loginItemError: String?
    public var keyAccess: KeyAccess = .off
    public var airpodsStatus: (UInt32, String)?
    public var inputControls = Controls()
    public var outputControls = Controls()
    public var shown = false
    public var maxHeight: CGFloat?
    public var lidClosed = false
    public var displays = DisplayPanel()
    public var paired: [BluetoothDevice] = []
    public var bluetooth = BtConnections()
    public var settingsOpen = false
    public var visibilityOpen = false
    public var shortcutsOpen = false
    public var showShortcuts = false
    public var shortcutDeadline: Double?
    public var appearance = Appearance()
    public var live = false
    public var now: Double = 0
    public var pendingActions: [PickerAction] = []

    public init() {}

    public static func preview(dark: Bool = true) -> PickerModel {
        var model = PickerModel()
        model.version = "Version 1.0.0"
        model.devices = fixtureDevices()
        model.shown = true
        model.displays = .fixture()
        model.inputControls = Controls(volume: .known(0.65), muted: .known(false))
        model.outputControls = Controls(volume: .known(0.65), muted: .known(false))
        model.appearance = Appearance(dark: dark)
        model.priorities.sort(&model.devices)
        model.selectActiveOutput()
        return model
    }

    public static func previewOverview(dark: Bool = true) -> PickerModel {
        var model = preview(dark: dark)
        model.priorities.audioOpen = true
        model.priorities.displaysOpen = true
        return model
    }

    public static func previewDisplays(dark: Bool = true) -> PickerModel {
        var model = preview(dark: dark)
        model.priorities.audioOpen = false
        model.priorities.displaysOpen = true
        return model
    }

    public static func previewSettings(dark: Bool = true) -> PickerModel {
        var model = preview(dark: dark)
        model.addFixtureBluetooth(address: fixtureSony, name: "Sony Headphones")
        model.priorities.sort(&model.devices)
        model.selectActiveOutput()
        model.priorities.audioOpen = false
        model.priorities.displaysOpen = false
        model.settingsOpen = true
        model.visibilityOpen = true
        model.shortcutsOpen = true
        return model
    }

    public static func previewShortcuts(dark: Bool = true) -> PickerModel {
        var model = previewOverview(dark: dark)
        model.selectDevice("device-Output-MacBook Pro Speakers")
        model.showShortcuts = true
        return model
    }

    public static func previewStates(dark: Bool = true) -> PickerModel {
        let failed = "08-00-27-10-20-31"
        var model = previewOverview(dark: dark)
        model.addFixtureBluetooth(address: fixtureSony, name: "Sony Headphones")
        model.addFixtureBluetooth(address: failed, name: "AirPods Max")
        model.priorities.sort(&model.devices)
        model.priorities.skipClosedLidMic = true
        model.lidClosed = true
        if let output = model.controlledDevice(.output) {
            model.priorities.toggleHidden(output)
        }
        _ = model.bluetooth.start(address: fixtureSony, action: .connect(.output))
        if let req = model.bluetooth.start(address: failed, action: .connect(.output)) {
            model.bluetooth.fail(address: failed, request: req, error: req.timeoutMessage)
        }
        model.selectDevice("device-Output-MacBook Pro Speakers")
        return model
    }

    public mutating func addFixtureBluetooth(address: String, name: String) {
        let baseID = UInt32(900 + devices.count)
        devices.append(Device(
            id: baseID,
            uid: "Bluetooth:\(address):Input",
            name: name,
            direction: .input,
            active: false,
            available: false,
            canBeDefault: false,
            bluetooth: true
        ))
        devices.append(Device(
            id: baseID + 1,
            uid: "Bluetooth:\(address):Output",
            name: name,
            direction: .output,
            active: false,
            available: false,
            canBeDefault: false,
            bluetooth: true
        ))
    }

    public mutating func takeActions() -> [PickerAction] {
        let out = pendingActions
        pendingActions.removeAll()
        return out
    }

    public var visibleDevices: [Device] {
        devices.filter { $0.active || !priorities.isHidden($0) }
    }

    public func controlledDevice(_ direction: Direction) -> Device? {
        devices.first { $0.available && $0.direction == direction && $0.active }
    }

    public var inUseStereoHFPOutput: Device? {
        guard let output = controlledDevice(.output), output.supportsStereoHFP else { return nil }
        return output
    }

    public func lidBlocks(_ device: Device) -> Bool {
        priorities.skipClosedLidMic && lidClosed && device.builtIn && device.direction == .input
    }

    public func canSelect(_ device: Device) -> Bool {
        device.available && device.canBeDefault && !lidBlocks(device)
    }

    public func rowState(for device: Device) -> RowState {
        switch bluetooth.status(for: device) {
        case .failed(let action, let error): return .failed(action, error)
        case .pending(.connect): return .connecting
        case .pending(.disconnect): return .disconnecting
        case .idle:
            if lidBlocks(device) { return .lidClosed }
            if !device.available { return .disconnected }
            if device.active { return .inUse }
            return .idle
        }
    }

    public var selectedKey: String? {
        let vis = visibleDevices
        guard selected >= 0 && selected < vis.count else { return nil }
        return deviceKey(vis[selected])
    }

    public var panelOpacity: PanelOpacity {
        previewOpacity ?? priorities.panelOpacityOffset
    }

    public func controls(_ direction: Direction) -> Controls {
        direction == .input ? inputControls : outputControls
    }

    public mutating func setControls(_ direction: Direction, _ controls: Controls) {
        if direction == .input { inputControls = controls } else { outputControls = controls }
    }

    public var alertFlags: AlertFlags {
        var flags: AlertFlags = []
        if priorities.notifyInput { flags.insert(.micAlert) }
        if priorities.notifyOutput { flags.insert(.outputAlert) }
        if priorities.stereoHFP { flags.insert(.stereoHFP) }
        return flags
    }

    public mutating func queueAlerts() {
        pendingActions.append(.syncAlerts(alertFlags))
    }

    public mutating func queueTray() {
        let out = controlledDevice(.output)
        pendingActions.append(.syncTray(trayGlyph(mode: priorities.menuBarIcon, output: out), trayLabel(output: out)))
    }

    private mutating func flushDisplayEffects() {
        let fx = displays.takeEffects()
        if !fx.isEmpty { pendingActions.append(.displayEffects(fx)) }
    }

    public mutating func selectActiveOutput() {
        selected = visibleDevices.firstIndex { $0.direction == .output && $0.active } ?? 0
    }

    public mutating func selectDevice(_ key: String) {
        if let idx = visibleDevices.firstIndex(where: { deviceKey($0) == key }) {
            selected = idx
        }
    }

    public mutating func reselect(_ key: String?) {
        let vis = visibleDevices
        if let key, let idx = vis.firstIndex(where: { deviceKey($0) == key }) {
            selected = idx
        } else {
            selected = max(0, min(selected, vis.count - 1))
        }
    }

    @discardableResult
    public mutating func applyDevices(_ incoming: [Device]) -> Bool {
        let prevKey = selectedKey
        let btChanged = bluetooth.observe(incoming)
        if priorities.rememberBluetooth(incoming) {
            pendingActions.append(.savePriorities)
        }
        var next = incoming
        next.append(contentsOf: priorities.disconnectedBluetooth(devices: incoming, paired: paired))
        priorities.sort(&next)
        let changed = next != devices
        devices = next
        applyPriorities()
        reselect(prevKey)
        queueTray()
        return changed || btChanged
    }

    public func priorityTarget(_ direction: Direction) -> Device? {
        let lidForced = controlledDevice(direction).map(lidBlocks) ?? false
        guard priorities.automatic || lidForced else { return nil }
        guard let candidate = devices.first(where: {
            $0.direction == direction && canSelect($0) && !priorities.isHidden($0)
        }) else {
            return nil
        }
        return candidate.active ? nil : candidate
    }

    public mutating func applyPriorities() {
        for dir in [Direction.output, Direction.input] {
            if let target = priorityTarget(dir) {
                markActive(id: target.id, direction: dir)
                if live { pendingActions.append(.selectDefault(target)) }
            }
        }
    }

    public mutating func markActive(id: UInt32, direction: Direction) {
        for i in devices.indices where devices[i].direction == direction {
            devices[i].active = devices[i].available && devices[i].id == id
        }
        if direction == .output { queueTray() }
    }

    public mutating func togglePanel(click: ClickPoint?) {
        if shown {
            dismissPanel()
        } else {
            openPanel(click: click)
        }
    }

    public mutating func openPanel(click: ClickPoint? = nil) {
        problem = nil
        loginItemError = nil
        shown = true
        selectActiveOutput()
        if priorities.displaysOpen {
            displays.start()
            flushDisplayEffects()
        }
        pendingActions.append(.showWindow(click))
    }

    public mutating func dismissPanel() {
        shown = false
        displays.stop()
        flushDisplayEffects()
        settingsOpen = false
        visibilityOpen = false
        shortcutsOpen = false
        showShortcuts = false
        shortcutDeadline = nil
        previewOpacity = nil
        dropTarget = nil
        bluetooth.clearFailures()
        pendingActions.append(.dismissWindow)
    }

    public mutating func movePriority(from: Int, to: Int) {
        let vis = visibleDevices
        guard from >= 0, from < vis.count, to >= 0, to < vis.count, from != to else { return }
        guard vis[from].direction == vis[to].direction else { return }
        let key = deviceKey(vis[from])
        let dir = vis[from].direction
        let lo = min(from, to)
        let hi = max(from, to)
        let affected = vis[lo...hi].map(\.uid)
        priorities.moveGroup(devices: devices, direction: dir, affectedUIDs: affected, towardsEnd: from < to)
        priorities.sort(&devices)
        pendingActions.append(.savePriorities)
        if let target = priorityTarget(dir) {
            markActive(id: target.id, direction: dir)
            if live { pendingActions.append(.selectDefault(target)) }
        }
        reselect(key)
    }

    public mutating func setVolume(direction: Direction, raw: Float) {
        guard raw.isFinite else { return }
        let clamped = min(max(raw, 0), 1)
        let value: Float = (direction == .output && clamped < 0.005) ? 0 : clamped
        let cur = controls(direction)
        let nextMuted: Control<Bool> = (direction == .output && cur.muted.isAvailable)
            ? .known(value < 0.005)
            : cur.muted
        setControls(direction, Controls(volume: .known(value), muted: nextMuted))
        if live, let dev = controlledDevice(direction) {
            pendingActions.append(.setVolume(device: dev, value: value))
        }
    }

    public mutating func toggleMute(_ direction: Direction) {
        let cur = controls(direction)
        guard cur.muted.isAvailable else { return }
        let next = !(cur.muted.value ?? false)
        setControls(direction, Controls(volume: cur.volume, muted: .known(next)))
        if live, let dev = controlledDevice(direction) {
            pendingActions.append(.setMuted(device: dev, muted: next))
        }
    }

    public mutating func setBluetoothConnection(key: String, connect: Bool) {
        guard let dev = devices.first(where: { deviceKey($0) == key }) else { return }
        guard dev.bluetooth,
              dev.available != connect,
              !(connect && lidBlocks(dev)),
              !(!connect && !priorities.bluetoothDisconnection),
              let addr = addressFromAudioUID(dev.uid) else {
            return
        }
        let action: BtAction = connect ? .connect(dev.direction) : .disconnect
        guard let request = bluetooth.start(address: addr, action: action) else { return }
        pendingActions.append(.connectBluetooth(address: addr, request: request))
    }

    public mutating func chooseSelected() {
        let vis = visibleDevices
        guard selected >= 0 && selected < vis.count else { return }
        let dev = vis[selected]
        if !dev.available {
            setBluetoothConnection(key: deviceKey(dev), connect: true)
            return
        }
        guard canSelect(dev), !priorities.automatic else { return }
        let key = deviceKey(dev)
        markActive(id: dev.id, direction: dev.direction)
        if live {
            pendingActions.append(.selectDefault(dev))
            dismissPanel()
        } else {
            reselect(key)
        }
    }

    public mutating func update(_ msg: PickerMsg) {
        switch msg {
        case .dismiss:
            if settingsOpen {
                settingsOpen = false
                previewOpacity = nil
            } else {
                dismissPanel()
            }
        case .toggleAudio:
            priorities.audioOpen.toggle()
            pendingActions.append(.savePriorities)
        case .toggleDisplays:
            priorities.displaysOpen.toggle()
            pendingActions.append(.savePriorities)
            if priorities.displaysOpen { displays.start() } else { displays.stop() }
            flushDisplayEffects()
        case .toggleSettings:
            settingsOpen.toggle()
            if !settingsOpen { previewOpacity = nil }
        case .toggleVisibility:
            visibilityOpen.toggle()
        case .previewOpacity(let op):
            previewOpacity = op
        case .setting(let setting):
            switch setting {
            case .openAtLogin(let on):
                if loginItemStatus == .requiresApproval && on {
                    pendingActions.append(.openLoginItems)
                } else {
                    pendingActions.append(.setOpenAtLogin(on))
                    if !live { loginItemStatus = on ? .enabled : .notRegistered }
                }
            case .automatic:
                let sel = selectedKey
                priorities.automatic.toggle()
                pendingActions.append(.savePriorities)
                if priorities.automatic {
                    applyPriorities()
                    reselect(sel)
                }
            case .compactRows:
                priorities.compactRows.toggle()
                pendingActions.append(.savePriorities)
            case .inputAlert:
                priorities.notifyInput.toggle()
                pendingActions.append(.savePriorities)
                queueAlerts()
            case .outputAlert:
                priorities.notifyOutput.toggle()
                pendingActions.append(.savePriorities)
                queueAlerts()
            case .bluetoothDisconnection:
                priorities.bluetoothDisconnection.toggle()
                pendingActions.append(.savePriorities)
            case .skipClosedLidMic:
                let sel = selectedKey
                priorities.skipClosedLidMic.toggle()
                pendingActions.append(.savePriorities)
                applyPriorities()
                reselect(sel)
            case .hardwareKeys:
                let on = !priorities.hardwareKeys
                priorities.hardwareKeys = on
                pendingActions.append(.savePriorities)
                pendingActions.append(.setMediaKeys(wanted: on, prompt: on))
                if !live { keyAccess = on ? .needed : .off }
            case .stereoHFP:
                priorities.stereoHFP.toggle()
                airpodsStatus = nil
                pendingActions.append(.savePriorities)
                queueAlerts()
            case .shortcuts:
                shortcutsOpen.toggle()
            case .menuBarIcon(let mode):
                priorities.menuBarIcon = mode
                pendingActions.append(.savePriorities)
                queueTray()
            case .panelOpacity(let op):
                previewOpacity = nil
                priorities.panelOpacityOffset = op
                pendingActions.append(.savePriorities)
            }
        case .selectDevice(let key):
            selectDevice(key)
        case .clickRow(let key, let clicks):
            selectDevice(key)
            if clicks >= 2 {
                if let dev = devices.first(where: { deviceKey($0) == key }), dev.bluetooth && !dev.available {
                    setBluetoothConnection(key: key, connect: true)
                } else {
                    chooseSelected()
                }
            }
        case .moveSelection(let delta):
            let count = visibleDevices.count
            if count == 0 {
                selected = 0
            } else {
                selected = max(0, min(selected + delta, count - 1))
            }
        case .selectDirection(let dir):
            if let idx = visibleDevices.firstIndex(where: { $0.direction == dir }) {
                selected = idx
            }
        case .reorderSelected(let delta):
            movePriority(from: selected, to: selected + delta)
        case .movePriority(let key, let delta):
            if let idx = visibleDevices.firstIndex(where: { deviceKey($0) == key }) {
                movePriority(from: idx, to: idx + delta)
            }
        case .dragPriority(let source, let target, let finished):
            dropTarget = nil
            guard let target, target != source else { return }
            let vis = visibleDevices
            guard let from = vis.firstIndex(where: { deviceKey($0) == source }),
                  let to = vis.firstIndex(where: { deviceKey($0) == target }),
                  vis[from].direction == vis[to].direction else {
                return
            }
            if finished {
                movePriority(from: from, to: to)
            } else {
                dropTarget = (target, from < to)
            }
        case .chooseSelected:
            chooseSelected()
        case .toggleMute(let dir):
            toggleMute(dir)
        case .setVolume(let dir, let val):
            setVolume(direction: dir, raw: val)
        case .adjustVolume(let dir, let delta):
            let base = controls(dir).volume.value ?? initialDDCVolume
            setVolume(direction: dir, raw: base + delta)
        case .adjustBrightness(let delta):
            if priorities.displaysOpen {
                displays.adjustSelected(delta: delta)
                flushDisplayEffects()
            }
        case .display(let dmsg):
            switch dmsg {
            case .select(let uuid): displays.select(uuid: uuid)
            case .set(let uuid, let level): displays.set(uuid: uuid, level: level)
            case .preview(let uuid, let level): displays.preview(uuid: uuid, level: level)
            case .finish(let uuid, let level, let orig, let cancelled):
                displays.finishDrag(uuid: uuid, level: level, original: orig, cancelled: cancelled)
            case .choose(let uuid, let res):
                displays.chooseResolution(uuid: uuid, resolution: res)
            }
            flushDisplayEffects()
        case .toggleVisibilityFor(let key):
            guard let dev = devices.first(where: { deviceKey($0) == key }) else { return }
            let sel = selectedKey
            priorities.toggleHidden(dev)
            pendingActions.append(.savePriorities)
            applyPriorities()
            reselect(sel)
        case .toggleVisibilityGroup(let name):
            let group = devices.filter { $0.name == name }
            guard !group.isEmpty else { return }
            let hide = group.allSatisfy { !priorities.isHidden($0) }
            let sel = selectedKey
            for dev in group { priorities.setHidden(dev, hide: hide) }
            pendingActions.append(.savePriorities)
            applyPriorities()
            reselect(sel)
        case .connectBluetooth(let key, let connect):
            setBluetoothConnection(key: key, connect: connect)
        case .allowHardwareKeys:
            if priorities.hardwareKeys && keyAccess == .needed {
                pendingActions.append(.allowMediaKeys)
                if !live { keyAccess = .active }
            }
        case .openLoginItems:
            pendingActions.append(.openLoginItems)
        case .cmdHeld(let held):
            if held {
                if !showShortcuts && shortcutDeadline == nil {
                    shortcutDeadline = now + 0.3
                }
            } else {
                shortcutDeadline = nil
                showShortcuts = false
            }
        case .tick(let time):
            now = time
            if let deadline = shortcutDeadline, time >= deadline {
                shortcutDeadline = nil
                showShortcuts = true
            }
        }
    }
}
