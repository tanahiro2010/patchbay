import Foundation
import Testing
@testable import PatchbayCore

@Suite("Address and Identity")
struct AddressTests {
    @Test func canonicalAddresses() {
        #expect(canonicalAddress("aa:bb:cc:dd:ee:ff") == "AA-BB-CC-DD-EE-FF")
        #expect(canonicalAddress("08-00-27-10-20-30") == "08-00-27-10-20-30")
        #expect(canonicalAddress("aabbccddeeff") == "AA-BB-CC-DD-EE-FF")
        #expect(canonicalAddress("aa:bb:cc:dd:ee") == nil)
        #expect(canonicalAddress("not-an-address") == nil)
    }

    @Test func audioUIDParsing() {
        #expect(addressFromAudioUID("08-00-27-10-20-30:output") == "08-00-27-10-20-30")
        #expect(addressFromAudioUID("aa:bb:cc:dd:ee:ff:Input") == "AA-BB-CC-DD-EE-FF")
        #expect(addressFromAudioUID("Bluetooth:08-00-27-10-20-30:Output") == "08-00-27-10-20-30")
        #expect(addressFromAudioUID("Bluetooth-aabbccddeeff") == "AA-BB-CC-DD-EE-FF")
        #expect(addressFromAudioUID("BuiltInSpeakerDevice") == nil)
        #expect(priorityUID("08-00-27-10-20-30:output") == "Bluetooth:08-00-27-10-20-30")
        #expect(priorityUID("BuiltInSpeakerDevice") == "BuiltInSpeakerDevice")
    }

    @Test func versionFormatting() {
        #expect(formatVersionLabel("1.2.3") == "Version 1.2.3")
        #expect(formatVersionLabel("1.2.3-nightly.2026+abc123") == "Nightly abc123")
        #expect(formatVersionLabel(nil) == "Version \(PatchbayConstants.fallbackVersion)")
        #expect(formatVersionLabel("  ") == "Version \(PatchbayConstants.fallbackVersion)")
    }
}

@Suite("Device Kind and Tray")
struct DeviceKindTests {
    @Test func classifiesDevices() {
        #expect(DeviceKind.of(Device(name: "MacBook Pro Speakers", builtIn: true)) == .builtIn)
        #expect(DeviceKind.of(Device(name: "AirPods Pro", bluetooth: true)) == .earbuds)
        #expect(DeviceKind.of(Device(name: "AirPods Max", bluetooth: true)) == .headphones)
        #expect(DeviceKind.of(Device(name: "Sony WH-1000XM5", bluetooth: true)) == .headphones)
        #expect(DeviceKind.of(Device(name: "BlackHole 2ch")) == .virtual)
        #expect(DeviceKind.of(Device(name: "Studio Display")) == .display)
        #expect(DeviceKind.of(Device(name: "iPhone Microphone")) == .phone)
        #expect(DeviceKind.of(Device(name: "Logitech C922 Webcam")) == .camera)
        #expect(DeviceKind.of(Device(name: "USB Audio Interface")) == .other)
    }

    @Test func trayGlyphAndLabel() {
        let out = Device(name: "AirPods Pro", direction: .output, bluetooth: true)
        #expect(trayGlyph(mode: .output, output: out) == .kind(.earbuds))
        #expect(trayGlyph(mode: .fixed, output: out) == .mark)
        #expect(trayGlyph(mode: .output, output: nil) == .mark)
        #expect(trayLabel(output: out) == "Patchbay — AirPods Pro")
        #expect(trayLabel(output: nil) == "Patchbay")
    }
}

@Suite("Priorities and Persistence")
struct PrioritiesTests {
    @Test func opacityClampingAndBaselines() {
        #expect(PanelOpacity().percent(dark: true) == 66)
        #expect(PanelOpacity().percent(dark: false) == 62)
        #expect(PanelOpacity(offset: -999).offset == PanelOpacity.minOffset)
        #expect(PanelOpacity(offset: 999).offset == PanelOpacity.maxOffset)
        #expect(PanelOpacity.fromPercent(100, dark: true).offset == PanelOpacity.maxOffset)
        #expect(PanelOpacity.fromPercent(0, dark: false).offset == PanelOpacity.minOffset)
        #expect(PanelOpacity.fromPercent(70, dark: true).offset == 4)
    }

    @Test func jsonBackwardCompatibility() throws {
        let json = """
        {
          "automatic": true,
          "menu_bar_icon": "fixed",
          "dim_closed_lid_mic": true,
          "panel_opacity_offset": 12,
          "output": ["a", "b"],
          "hidden_input": ["mic-1"]
        }
        """
        let decoded = try JSONDecoder().decode(Priorities.self, from: Data(json.utf8))
        #expect(decoded.automatic == true)
        #expect(decoded.menuBarIcon == .fixed)
        #expect(decoded.skipClosedLidMic == true)
        #expect(decoded.panelOpacityOffset.offset == 12)
        #expect(decoded.notifyInput == true)
        #expect(decoded.notifyOutput == false)
        #expect(decoded.audioOpen == true)
        #expect(decoded.displaysOpen == false)
        #expect(decoded.output == ["a", "b"])
        #expect(decoded.hiddenInput == ["mic-1"])

        let encoded = try JSONEncoder().encode(decoded)
        let roundTrip = try JSONDecoder().decode(Priorities.self, from: encoded)
        #expect(roundTrip == decoded)
    }

    @Test func sortingAndUnpluggedSlotPreservation() {
        var priorities = Priorities()
        priorities.output = ["u1", "unplugged", "u2", "u3"]
        var devices = [
            Device(id: 3, uid: "u3", name: "Charlie", direction: .output),
            Device(id: 1, uid: "u1", name: "Alpha", direction: .output),
            Device(id: 4, uid: "u4", name: "Beta", direction: .output),
            Device(id: 2, uid: "u2", name: "Delta", direction: .output),
            Device(id: 5, uid: "in1", name: "Mic", direction: .input)
        ]
        priorities.sort(&devices)
        #expect(devices.map(\.uid) == ["in1", "u1", "u2", "u3", "u4"])

        priorities.moveGroup(
            devices: devices,
            direction: .output,
            affectedUIDs: ["u1", "u2"],
            towardsEnd: true
        )
        #expect(priorities.output == ["u2", "unplugged", "u1", "u3", "u4"])
    }

    @Test func disconnectedBluetoothPlaceholders() {
        var priorities = Priorities()
        let connected = Device(
            id: 10,
            uid: "08-00-27-10-20-30:output",
            name: "Sony Headphones",
            direction: .output,
            available: true,
            bluetooth: true
        )
        #expect(priorities.rememberBluetooth([connected]) == true)
        #expect(priorities.bluetoothOutput["Bluetooth:08-00-27-10-20-30"] == "Sony Headphones")

        let paired = [
            BluetoothDevice(name: "08-00-27-10-20-30", address: "08-00-27-10-20-30", connected: false, hasOutput: true, hasInput: false)
        ]
        let offline = priorities.disconnectedBluetooth(devices: [], paired: paired)
        #expect(offline.count == 1)
        #expect(offline[0].name == "Sony Headphones")
        #expect(offline[0].available == false)
        #expect(offline[0].direction == .output)
    }

    @Test func priorityFileSaveAndRecovery() throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("patchbay-test-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: dir) }
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let url = dir.appendingPathComponent("audio.json")
        try Data("{not valid json".utf8).write(to: url)

        var (file, loaded) = PriorityFile.load(url: url)
        #expect(file.loadError != nil)
        #expect(file.allowsAutomaticSave == false)
        loaded.automatic = true
        try file.save(loaded)
        #expect(FileManager.default.fileExists(atPath: url.appendingPathExtension("bad-1").path))

        let (reloadedFile, reloaded) = PriorityFile.load(url: url)
        #expect(reloadedFile.loadError == nil)
        #expect(reloaded.automatic == true)
    }
}

@Suite("Bluetooth State and Activity")
struct BluetoothAndActivityTests {
    @Test func bluetoothConnectFailRetryAndObserve() {
        var bt = BtConnections()
        let addr = "08-00-27-10-20-30"
        let offline = Device(id: 0, uid: "Bluetooth:\(addr):Output", name: "Sony", direction: .output, available: false, bluetooth: true)
        let online = Device(id: 7, uid: "\(addr):output", name: "Sony", direction: .output, available: true, bluetooth: true)

        let req = bt.start(address: addr, action: .connect(.output))
        #expect(req != nil)
        #expect(bt.start(address: addr, action: .connect(.output)) == nil)
        #expect(bt.status(for: offline) == .pending(.connect(.output)))

        let stale = BtRequest(id: 999, action: .connect(.output))
        #expect(bt.fail(address: addr, request: stale, error: "stale") == false)
        #expect(bt.fail(address: addr, request: req!, error: "timed out") == true)
        #expect(bt.status(for: offline) == .failed(.connect(.output), "timed out"))

        let retry = bt.start(address: addr, action: .connect(.output))
        #expect(retry != nil)
        #expect(bt.observe([online]) == true)
        #expect(bt.status(for: online) == .idle)
    }

    @Test func activityChangeDetectsNewRoutesAndTruncates() {
        let prev = [ActiveRoute(id: 1, name: "Mic A", direction: .input)]
        let cur = [
            ActiveRoute(id: 1, name: "Mic A", direction: .input),
            ActiveRoute(id: 2, name: "Mic B", direction: .input),
            ActiveRoute(id: 3, name: "Mic C", direction: .input),
            ActiveRoute(id: 4, name: "Mic D", direction: .input)
        ]
        let diff = activityChange(previous: prev, current: cur)
        #expect(diff == Activity(input: "Mic A · Mic B · Mic C +1", output: ""))
        #expect(activityChange(previous: cur, current: cur) == nil)
    }
}

@Suite("Display Panel and Resolutions")
struct DisplayPanelTests {
    @Test func modeCurationAndRefreshLabels() {
        let ultra = fixtureUltrawideModes()
        #expect(ultra.choices.count == 5)
        #expect(ultra.currentChoice?.isDefault == true)
        #expect(ultra.choices.last?.isNative == true)
        #expect(refreshLabel(0) == "Variable")
        #expect(refreshLabel(120_000) == "120 Hz")
        #expect(refreshLabel(59_940) == "59.94 Hz")
        #expect(Resolution.parse("3072x1280@6144x2560")?.isHiDPI == true)
        #expect(Resolution.parse("invalid") == nil)
    }

    @Test func brightnessCoalescingAndSessionInvalidation() {
        var panel = DisplayPanel.live()
        panel.start()
        let startFX = panel.takeEffects()
        #expect(startFX == [.start(1)])

        let disp = Display(uuid: "studio", name: "Editing Monitor")
        let screen = Screen(id: 1001, uuid: "studio", name: "Editing Monitor", builtin: false)
        #expect(panel.refreshed(session: 99, levels: [(disp, 0.5)], screens: []) == false)
        #expect(panel.refreshed(session: 1, levels: [(disp, 0.5)], screens: [(screen, fixtureUltrawideModes())]) == true)

        panel.preview(uuid: "studio", level: 0.7)
        #expect(panel.takeEffects() == [.write(.brightness(disp, 0.7))])
        #expect(panel.keyApplied(uuid: "studio", level: 0.2) == false)

        panel.preview(uuid: "studio", level: 0.8)
        panel.preview(uuid: "studio", level: 0.9)
        #expect(panel.takeEffects().isEmpty)

        panel.brightnessWritten(session: 1, uuid: "studio", error: nil)
        #expect(panel.takeEffects() == [.write(.brightness(disp, 0.9))])

        panel.finishDrag(uuid: "studio", level: 0.9, original: 0.5, cancelled: false)
        panel.brightnessWritten(session: 1, uuid: "studio", error: nil)
        #expect(panel.keyApplied(uuid: "studio", level: 0.4) == true)
        #expect(panel.level(uuid: "studio") == 0.4)
    }
}

@Suite("Hardware Media Keys")
struct MediaKeysTests {
    @Test func decodeAndModifiers() {
        let up = decodeMediaKey(subtype: 8, data1: (0 << 16) | (0xA << 8))
        #expect(up?.0 == .volumeUp && up?.1 == .down)
        let down = decodeMediaKey(subtype: 8, data1: (1 << 16) | (0xA << 8) | 1)
        #expect(down?.0 == .volumeDown && down?.1 == .repeat)
        let mute = decodeMediaKey(subtype: 8, data1: (7 << 16) | (0xB << 8))
        #expect(mute?.0 == .mute && mute?.1 == .up)
        let bright = decodeMediaKey(subtype: 8, data1: (2 << 16) | (0xA << 8))
        #expect(bright?.0 == .brightnessUp && bright?.1 == .down)
        #expect(decodeMediaKey(subtype: 7, data1: (0 << 16) | (0xA << 8)) == nil)

        #expect(mediaKeyModifiers(0) == .coarse)
        #expect(mediaKeyModifiers(0x8_0000) == nil)
        #expect(mediaKeyModifiers(0x8_0000 | 0x2_0000) == .fine)
        #expect(mediaKeyModifiers(0x10_0000) == nil)
    }

    @Test func latchAndFolding() {
        var latch = MediaKeyLatch()
        let gate = MediaKeyGate(volume: 42, mute: true, displays: [1001], mainDisplay: 1001)
        #expect(latch.decide(key: .mute, phase: .down, step: .coarse, cursorDisplay: 1001, gate: gate, reconfiguring: false) == .act(.toggleMute(device: 42)))
        #expect(latch.decide(key: .mute, phase: .repeat, step: .coarse, cursorDisplay: 1001, gate: gate, reconfiguring: false) == .swallow)
        #expect(latch.decide(key: .mute, phase: .up, step: .coarse, cursorDisplay: 1001, gate: gate, reconfiguring: false) == .swallow)

        let batch = foldMediaKeys([
            .toggleMute(device: 42),
            .volume(device: 42, up: true, step: .coarse),
            .brightness(display: 1001, up: false, step: .fine)
        ])
        #expect(batch.audio[42]?.toggleMute == false)
        #expect(batch.audio[42]?.mutedAfter(true) == false)
        #expect(batch.brightness[1001]?.count == 1)
        #expect(abs(nextLevel(0.5, up: true, step: .coarse) - 9.0 / 16.0) < 0.0001)
        #expect(abs(nextLevel(0.5, up: true, step: .fine) - (0.5 + 1.0 / 64.0)) < 0.0001)
    }
}

@Suite("PickerModel State Machine")
struct PickerModelTests {
    @Test(arguments: [false, true])
    func trayClickClosesTheWholePanelAndReopensAtTheClick(settingsOpen: Bool) {
        var model = settingsOpen ? PickerModel.previewSettings() : PickerModel.preview()
        let click = ClickPoint(x: 120, y: 840)

        model.togglePanel(click: click)
        #expect(!model.shown)
        #expect(!model.settingsOpen)
        #expect(model.takeActions() == [.dismissWindow])

        model.togglePanel(click: click)
        #expect(model.shown)
        #expect(model.takeActions() == [.showWindow(click)])
    }

    @Test func trayClickAfterFocusLossOpensImmediatelyAndExplicitOpenNeverToggles() {
        var model = PickerModel.preview()
        model.dismissPanel()
        #expect(model.takeActions() == [.dismissWindow])

        model.togglePanel(click: nil)
        #expect(model.shown)
        #expect(model.takeActions() == [.showWindow(nil)])

        model.openPanel()
        #expect(model.shown)
        #expect(model.takeActions() == [.showWindow(nil)])
    }

    @Test func reopeningClearsTransientPickerState() {
        var model = PickerModel.previewSettings()
        model.update(.cmdHeld(true))
        model.update(.tick(0.35))
        #expect(model.showShortcuts)
        model.update(.dragPriority(source: "device-Output-AirPods Pro", target: "device-Output-Studio Display", finished: false))
        #expect(model.dropTarget != nil)
        model.dismissPanel()
        model.openPanel()
        model.update(.tick(1))
        #expect(!model.settingsOpen)
        #expect(!model.visibilityOpen)
        #expect(!model.shortcutsOpen)
        #expect(!model.showShortcuts)
        #expect(model.dropTarget == nil)
        #expect(model.selectedKey == "device-Output-AirPods Pro")
    }

    @Test func loginItemRequiresApproval() {
        var model = PickerModel.preview()
        model.loginItemStatus = .requiresApproval
        model.update(.setting(.openAtLogin(true)))
        let actions = model.takeActions()
        #expect(actions.count == 1)
        #expect(actions.contains { if case .openLoginItems = $0 { true } else { false } })
        #expect(model.loginItemStatus == .requiresApproval)
    }

    @Test func navigationReorderAndDrag() {
        var model = PickerModel.preview()
        let initialOrder = model.visibleDevices.filter { $0.direction == .output }.map(\.uid)
        #expect(initialOrder.count == 3)
        model.selectDevice("device-Output-AirPods Pro")
        model.update(.reorderSelected(1))
        let movedOrder = model.visibleDevices.filter { $0.direction == .output }.map(\.uid)
        #expect(movedOrder[0] == initialOrder[1])
        #expect(movedOrder[1] == initialOrder[0])

        model.update(.dragPriority(source: "device-Output-AirPods Pro", target: "device-Output-Studio Display", finished: false))
        #expect(model.dropTarget?.key == "device-Output-Studio Display")
        #expect(model.dropTarget?.after == true)

        model.update(.dragPriority(source: "device-Output-AirPods Pro", target: "device-Output-Studio Display", finished: true))
        #expect(model.dropTarget == nil)
        let afterDrag = model.visibleDevices.filter { $0.direction == .output }.map(\.uid)
        #expect(afterDrag.last == "AirPods Pro")
    }

    @Test func lidClosedMicSkipAndAutomaticFallback() {
        var model = PickerModel.preview()
        model.lidClosed = true
        model.update(.setting(.skipClosedLidMic))
        #expect(model.controlledDevice(.input)?.uid == "USB Audio Interface")
        let builtIn = model.devices.first { $0.uid == "MacBook Pro Microphone" }!
        #expect(model.rowState(for: builtIn) == .lidClosed)
        #expect(model.canSelect(builtIn) == false)
    }

    @Test func doubleClickDisconnectedBluetoothConnects() {
        var model = PickerModel.preview()
        model.addFixtureBluetooth(address: PickerModel.fixtureSony, name: "Sony Headphones")
        model.priorities.sort(&model.devices)
        _ = model.takeActions()

        let key = "device-Output-Bluetooth:\(PickerModel.fixtureSony)"
        model.update(.clickRow(key: key, clicks: 2))
        let actions = model.takeActions()
        #expect(actions.contains {
            if case .connectBluetooth(let addr, let req) = $0 {
                return addr == PickerModel.fixtureSony && req.action == .connect(.output)
            }
            return false
        })
    }

    @Test func cmdHoldShortcutsDelayAndSettingsDismiss() {
        var model = PickerModel.preview()
        model.update(.tick(1.0))
        model.update(.cmdHeld(true))
        #expect(model.showShortcuts == false)
        model.update(.tick(1.2))
        #expect(model.showShortcuts == false)
        model.update(.tick(1.35))
        #expect(model.showShortcuts == true)
        model.update(.cmdHeld(false))
        #expect(model.showShortcuts == false)

        model.update(.toggleSettings)
        #expect(model.settingsOpen == true)
        model.update(.dismiss)
        #expect(model.settingsOpen == false)
        #expect(model.shown == true)
        model.update(.dismiss)
        #expect(model.shown == false)
    }

    @Test func volumeMuteSyncAndVisibilityGroup() {
        var model = PickerModel.preview()
        model.update(.setVolume(direction: .output, value: 0.001))
        #expect(model.outputControls.volume == .known(0))
        #expect(model.outputControls.muted == .known(true))

        model.update(.setVolume(direction: .output, value: 0.5))
        #expect(model.outputControls.muted == .known(false))

        model.update(.toggleVisibilityGroup("Studio Display"))
        #expect(model.visibleDevices.contains { $0.name == "Studio Display" } == false)
        model.update(.toggleVisibilityGroup("Studio Display"))
        #expect(model.visibleDevices.contains { $0.name == "Studio Display" } == true)
    }
}
