import AppKit
import PatchbayCore

@MainActor
final class PickerContentView: NSView {
    private let card: GlassCardView
    private let scrollView = NSScrollView()
    private let document = FlippedView()
    private var rowViews: [DeviceRowView] = []
    private var menuProxies: [MenuActionProxy] = []
    private let headless: Bool
    var onMsg: ((PickerMsg) -> Void)?

    private(set) var contentHeight: CGFloat = 120

    init(headless: Bool) {
        self.headless = headless
        self.card = GlassCardView(cornerRadius: 23, headless: headless)
        super.init(frame: NSRect(x: 0, y: 0, width: PickerModel.panelWidth, height: 400))
        wantsLayer = true
        card.translatesAutoresizingMaskIntoConstraints = false
        addSubview(card)
        NSLayoutConstraint.activate([
            card.leadingAnchor.constraint(equalTo: leadingAnchor),
            card.trailingAnchor.constraint(equalTo: trailingAnchor),
            card.topAnchor.constraint(equalTo: topAnchor),
            card.bottomAnchor.constraint(equalTo: bottomAnchor)
        ])

        scrollView.drawsBackground = false
        scrollView.contentView.drawsBackground = false
        scrollView.hasVerticalScroller = true
        scrollView.autohidesScrollers = true
        scrollView.scrollerStyle = .overlay
        scrollView.documentView = document
        scrollView.translatesAutoresizingMaskIntoConstraints = false
        card.bodyView.addSubview(scrollView)
        NSLayoutConstraint.activate([
            scrollView.leadingAnchor.constraint(equalTo: card.bodyView.leadingAnchor),
            scrollView.trailingAnchor.constraint(equalTo: card.bodyView.trailingAnchor),
            scrollView.topAnchor.constraint(equalTo: card.bodyView.topAnchor),
            scrollView.bottomAnchor.constraint(equalTo: card.bodyView.bottomAnchor)
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    override var acceptsFirstResponder: Bool { true }

    override func keyDown(with event: NSEvent) {
        let flags = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        let cmd = flags.contains(.command)
        let chars = event.charactersIgnoringModifiers?.lowercased() ?? ""
        switch event.keyCode {
        case 53:
            onMsg?(.dismiss)
            return
        case 126:
            onMsg?(cmd ? .reorderSelected(-1) : .moveSelection(-1))
            return
        case 125:
            onMsg?(cmd ? .reorderSelected(1) : .moveSelection(1))
            return
        case 123 where !cmd:
            onMsg?(.selectDirection(.output))
            return
        case 124 where !cmd:
            onMsg?(.selectDirection(.input))
            return
        case 36, 76:
            if !event.isARepeat { onMsg?(.chooseSelected) }
            return
        default:
            break
        }
        if cmd {
            switch chars {
            case "k": onMsg?(.reorderSelected(-1)); return
            case "j": onMsg?(.reorderSelected(1)); return
            case "m": if !event.isARepeat { onMsg?(.toggleMute(.output)) }; return
            case "-": onMsg?(.adjustVolume(direction: .output, delta: -0.05)); return
            case "=", "+": onMsg?(.adjustVolume(direction: .output, delta: 0.05)); return
            case "[": onMsg?(.adjustBrightness(-0.05)); return
            case "]": onMsg?(.adjustBrightness(0.05)); return
            case ",": if !event.isARepeat { onMsg?(.toggleSettings) }; return
            case "t": if !event.isARepeat { onMsg?(.setting(.automatic)) }; return
            case "i": if !event.isARepeat { onMsg?(.setting(.inputAlert)) }; return
            case "o": if !event.isARepeat { onMsg?(.setting(.outputAlert)) }; return
            default: break
            }
        }
        super.keyDown(with: event)
    }

    override func flagsChanged(with event: NSEvent) {
        let cmd = event.modifierFlags.contains(.command)
        onMsg?(.cmdHeld(cmd))
    }

    func render(_ model: PickerModel) {
        let palette = Palette(appearance: model.appearance, opacity: model.panelOpacity, headless: headless)
        card.apply(palette: palette)
        appearance = NSAppearance(named: palette.dark ? .darkAqua : .aqua)

        document.subviews.forEach { $0.removeFromSuperview() }
        rowViews.removeAll()
        menuProxies.removeAll()

        let w = PickerModel.panelWidth
        let innerW = w - 16
        var y: CGFloat = 8

        y = addAudioSection(model, palette: palette, y: y, width: innerW)
        y += 6
        y = addSeparator(palette: palette, y: y, width: innerW)
        y += 6
        y = addDisplaysSection(model, palette: palette, y: y, width: innerW)
        y += 6
        y = addSeparator(palette: palette, y: y, width: innerW)
        y += 6
        y = addSettingsSection(model, palette: palette, y: y, width: innerW)
        y += 8

        contentHeight = y
        let visibleH = model.maxHeight.map { min(y, $0) } ?? y
        document.frame = NSRect(x: 0, y: 0, width: w, height: y)
        if frame.size != NSSize(width: w, height: visibleH) {
            frame.size = NSSize(width: w, height: visibleH)
        }
    }

    private func addSeparator(palette: Palette, y: CGFloat, width: CGFloat) -> CGFloat {
        let line = NSView(frame: NSRect(x: 16, y: y, width: width - 16, height: 1))
        line.wantsLayer = true
        line.layer?.backgroundColor = palette.separator.cgColor
        document.addSubview(line)
        return y + 1
    }

    private func addHeading(_ title: String, palette: Palette, y: CGFloat, width: CGFloat) -> CGFloat {
        let lbl = makeLabel(title, size: 11.5, weight: .semibold, color: palette.secondary)
        lbl.frame = NSRect(x: 16, y: y + 4, width: width - 16, height: 14)
        document.addSubview(lbl)
        return y + 22
    }

    private func addDisclosure(
        _ title: String,
        expanded: Bool,
        hint: String? = nil,
        palette: Palette,
        y: CGFloat,
        width: CGFloat,
        onPress: @escaping () -> Void
    ) -> CGFloat {
        let row = HoverRowView(cornerRadius: 8)
        row.hoverColor = palette.hover
        row.pressColor = palette.press
        row.onPress = onPress
        row.frame = NSRect(x: 8, y: y, width: width, height: 28)

        let lbl = makeLabel(title, size: 13, weight: .semibold, color: palette.label)
        lbl.frame = NSRect(x: 8, y: 6, width: width - 64, height: 16)
        row.addSubview(lbl)

        let chev = NSImageView(frame: NSRect(x: width - 20, y: 8, width: 12, height: 12))
        chev.image = makeSymbolImage(expanded ? "chevron.down" : "chevron.right", pointSize: 9.5, weight: .semibold, color: palette.secondary)
        row.addSubview(chev)

        if let hint {
            let hField = makeLabel(hint, size: 11, weight: .medium, color: palette.secondary, alignment: .right)
            hField.frame = NSRect(x: width - 56, y: 7, width: 32, height: 14)
            row.addSubview(hField)
        }
        document.addSubview(row)
        return y + 28
    }

    private func addSwitchRow(
        _ title: String,
        titleSize: CGFloat,
        isOn: Bool,
        trailing: String? = nil,
        indent: CGFloat = 0,
        palette: Palette,
        y: CGFloat,
        width: CGFloat,
        onToggle: @escaping () -> Void
    ) -> CGFloat {
        let row = HoverRowView(cornerRadius: 7)
        row.hoverColor = palette.hover
        row.pressColor = palette.press
        row.onPress = onToggle
        row.frame = NSRect(x: 8 + indent, y: y, width: width - indent, height: 26)
        let rw = row.frame.width

        let sw = PatchbaySwitch(isOn: isOn, palette: palette)
        sw.onToggle = onToggle
        sw.frame = NSRect(x: rw - 40, y: 4, width: 32, height: 18)
        row.addSubview(sw)

        var labelRight = sw.frame.minX - 8
        if let trailing, !trailing.isEmpty {
            let tField = makeLabel(trailing, size: 11, weight: .medium, color: palette.secondary, alignment: .right)
            let tw = min(tField.intrinsicContentSize.width + 4, 150)
            tField.frame = NSRect(x: sw.frame.minX - 8 - tw, y: 6, width: tw, height: 14)
            row.addSubview(tField)
            labelRight = tField.frame.minX - 6
        }

        let lbl = makeLabel(title, size: titleSize, weight: .regular, color: palette.label)
        lbl.frame = NSRect(x: 8, y: (26 - 16) * 0.5, width: max(labelRight - 8, 40), height: 16)
        row.addSubview(lbl)
        document.addSubview(row)
        return y + 26
    }

    private func addAudioSection(_ model: PickerModel, palette: Palette, y startY: CGFloat, width: CGFloat) -> CGFloat {
        var y = addDisclosure("Audio", expanded: model.priorities.audioOpen, palette: palette, y: startY, width: width) { [weak self] in
            self?.onMsg?(.toggleAudio)
        }
        if let err = model.priorityError {
            let lbl = makeLabel(err, size: 11, weight: .semibold, color: palette.warning)
            lbl.frame = NSRect(x: 16, y: y + 2, width: width - 16, height: 16)
            document.addSubview(lbl)
            y += 20
        }
        if model.priorities.audioOpen {
            y += 2
            let visible = model.visibleDevices
            y = addDeviceList(model, visible: visible, direction: .input, palette: palette, y: y, width: width)
            y += 10
            y = addDeviceList(model, visible: visible, direction: .output, palette: palette, y: y, width: width)
        }
        if let problem = model.problem {
            let lbl = makeLabel(problem, size: 11, weight: .semibold, color: palette.warning)
            lbl.frame = NSRect(x: 16, y: y + 2, width: width - 16, height: 16)
            document.addSubview(lbl)
            y += 20
        }
        return y
    }

    private func addDeviceList(
        _ model: PickerModel,
        visible: [Device],
        direction: Direction,
        palette: Palette,
        y startY: CGFloat,
        width: CGFloat
    ) -> CGFloat {
        var y = addHeading(direction.label, palette: palette, y: startY, width: width)
        let compact = model.priorities.compactRows
        let rowH: CGFloat = compact ? 24 : 28
        let stereoOut = model.inUseStereoHFPOutput
        var rank = 0
        for (idx, device) in visible.enumerated() where device.direction == direction {
            rank += 1
            let key = deviceKey(device)
            let dropAfter: Bool? = model.dropTarget?.key == key ? model.dropTarget?.after : nil
            let row = DeviceRowView(
                device: device,
                rank: rank,
                selected: idx == model.selected,
                state: model.rowState(for: device),
                hidden: device.active && model.priorities.isHidden(device),
                compact: compact,
                showShortcuts: model.showShortcuts,
                dropAfter: dropAfter,
                palette: palette
            )
            row.frame = NSRect(x: 8, y: y, width: width, height: rowH)
            row.onClick = { [weak self] clicks in
                self?.onMsg?(.clickRow(key: key, clicks: clicks))
            }
            row.onContextMenu = { [weak self] in
                self?.buildDeviceMenu(model: model, device: device, visible: visible, index: idx)
            }
            row.onDragEvent = { [weak self] winPt, finished, _ in
                guard let self else { return }
                let docPt = self.document.convert(winPt, from: nil)
                let hit = self.rowViews.first { $0.frame.contains(docPt) }?.rowKey
                self.onMsg?(.dragPriority(source: key, target: hit, finished: finished))
            }
            document.addSubview(row)
            rowViews.append(row)
            y += rowH

            if stereoOut == device {
                let status: String? = if model.priorities.stereoHFP {
                    if let cur = model.airpodsStatus, cur.0 == device.id {
                        cur.1 == AirPodsStatus.active.label ? nil : cur.1
                    } else {
                        "Checking AirPods…"
                    }
                } else {
                    nil
                }
                y = addSwitchRow(
                    "Stereo HFP",
                    titleSize: 11.5,
                    isOn: model.priorities.stereoHFP,
                    trailing: status,
                    indent: 50,
                    palette: palette,
                    y: y,
                    width: width
                ) { [weak self] in
                    self?.onMsg?(.setting(.stereoHFP))
                }
            }
        }
        if rank == 0 {
            let empty = makeLabel("No devices", size: 11, weight: .medium, color: palette.tertiary)
            empty.frame = NSRect(x: 66, y: y + 7, width: width - 66, height: 14)
            document.addSubview(empty)
            y += 28
        }
        return addAudioControls(model, direction: direction, palette: palette, y: y, width: width)
    }

    private func buildDeviceMenu(model: PickerModel, device: Device, visible: [Device], index: Int) -> NSMenu {
        let menu = NSMenu()
        let key = deviceKey(device)
        func addItem(_ title: String, symbol: String, keyEq: String = "", enabled: Bool = true, action: @escaping () -> Void) {
            let proxy = MenuActionProxy(action)
            menuProxies.append(proxy)
            let item = NSMenuItem(title: title, action: #selector(MenuActionProxy.invoke(_:)), keyEquivalent: keyEq)
            item.target = proxy
            item.isEnabled = enabled
            if !keyEq.isEmpty { item.keyEquivalentModifierMask = .command }
            item.image = NSImage(systemSymbolName: symbol, accessibilityDescription: nil)
            menu.addItem(item)
        }
        let state = model.rowState(for: device)
        let busy = state == .connecting || state == .disconnecting
        if device.bluetooth && addressFromAudioUID(device.uid) != nil && !busy {
            if !device.available {
                addItem("Connect", symbol: "link") { [weak self] in
                    self?.onMsg?(.connectBluetooth(key: key, connect: true))
                }
            } else if model.priorities.bluetoothDisconnection {
                addItem("Disconnect", symbol: "link.badge.minus") { [weak self] in
                    self?.onMsg?(.connectBluetooth(key: key, connect: false))
                }
            }
        }
        let canUp = index > 0 && visible[index - 1].direction == device.direction
        let canDown = index + 1 < visible.count && visible[index + 1].direction == device.direction
        addItem("Move Up", symbol: "arrow.up", keyEq: "k", enabled: canUp) { [weak self] in
            self?.onMsg?(.movePriority(key: key, delta: -1))
        }
        addItem("Move Down", symbol: "arrow.down", keyEq: "j", enabled: canDown) { [weak self] in
            self?.onMsg?(.movePriority(key: key, delta: 1))
        }
        if !model.priorities.isHidden(device) {
            addItem("Hide from List", symbol: "eye.slash") { [weak self] in
                self?.onMsg?(.toggleVisibilityFor(key))
            }
        }
        return menu
    }

    private func addAudioControls(
        _ model: PickerModel,
        direction: Direction,
        palette: Palette,
        y: CGFloat,
        width: CGFloat
    ) -> CGFloat {
        let isOut = direction == .output
        let ctrls = model.controls(direction)
        let muted = ctrls.muted.value == true
        let canMute = ctrls.muted.isAvailable

        let muteBtn = HoverRowView(cornerRadius: 6)
        muteBtn.frame = NSRect(x: 33, y: y, width: 28, height: 28)
        if canMute {
            muteBtn.hoverColor = palette.hover
            muteBtn.pressColor = palette.press
            muteBtn.onPress = { [weak self] in self?.onMsg?(.toggleMute(direction)) }
        }
        if isOut && canMute && model.showShortcuts {
            let mh = makeLabel("⌘M", size: 10, weight: .medium, color: palette.secondary, alignment: .center)
            mh.frame = NSRect(x: 0, y: 7, width: 28, height: 14)
            muteBtn.addSubview(mh)
        } else {
            let icon = NSImageView(frame: NSRect(x: 6, y: 6, width: 16, height: 16))
            icon.image = makeSymbolImage(
                audioSymbolName(direction: direction, muted: muted),
                pointSize: 13,
                weight: .medium,
                color: canMute ? palette.label : palette.tertiary
            )
            muteBtn.addSubview(icon)
        }
        document.addSubview(muteBtn)

        let sliderX: CGFloat = 66
        let readoutW: CGFloat = 44
        let sliderW = width + 8 - sliderX - readoutW - 16
        if ctrls.volume.isAvailable {
            let slider = PatchbaySlider(palette: palette)
            slider.level = ctrls.volume.value
            slider.muted = muted
            slider.frame = NSRect(x: sliderX, y: y, width: sliderW, height: 28)
            slider.onDrag = { [weak self] val, _ in
                self?.onMsg?(.setVolume(direction: direction, value: val))
            }
            document.addSubview(slider)

            let readout: String
            let weight: NSFont.Weight
            if isOut && model.showShortcuts {
                readout = "⌘− ⌘="
                weight = .medium
            } else if let lv = ctrls.volume.value {
                readout = muted ? "Muted" : "\(Int((lv * 100).rounded()))%"
                weight = muted ? .semibold : .medium
            } else {
                readout = "—"
                weight = .medium
            }
            let ro = makeLabel(readout, size: 11, weight: weight, color: palette.secondary, alignment: .right)
            ro.frame = NSRect(x: width - readoutW, y: y + 7, width: readoutW, height: 14)
            document.addSubview(ro)
        } else {
            let lbl = makeLabel("No volume control", size: 11, weight: .medium, color: palette.tertiary)
            lbl.frame = NSRect(x: sliderX, y: y + 7, width: width - sliderX, height: 14)
            document.addSubview(lbl)
        }
        return y + 28
    }

    private func addDisplaysSection(_ model: PickerModel, palette: Palette, y startY: CGFloat, width: CGFloat) -> CGFloat {
        var y = addDisclosure("Displays", expanded: model.priorities.displaysOpen, palette: palette, y: startY, width: width) { [weak self] in
            self?.onMsg?(.toggleDisplays)
        }
        guard model.priorities.displaysOpen else { return y }
        let panel = model.displays
        let brightnessOnly = panel.levels.filter { lv in !panel.screens.contains { $0.screen.owns(lv.display) } }
        let blocks = panel.screens.count + brightnessOnly.count
        if blocks == 0 {
            let lbl = makeLabel(panel.ready ? "No displays" : "Finding displays…", size: 11, weight: .medium, color: palette.secondary)
            lbl.frame = NSRect(x: 66, y: y + 7, width: width - 66, height: 14)
            document.addSubview(lbl)
            y += 28
        }
        for entry in panel.screens {
            if blocks > 1 { y = addHeading(entry.screen.name, palette: palette, y: y, width: width) }
            if let lv = panel.levelFor(entry.screen) {
                y = addBrightnessRow(model, entry: lv, palette: palette, y: y, width: width)
            }
            y = addResolutionRow(entry, applying: panel.applying, palette: palette, y: y, width: width)
        }
        for lv in brightnessOnly {
            if blocks > 1 { y = addHeading(lv.display.name, palette: palette, y: y, width: width) }
            y = addBrightnessRow(model, entry: lv, palette: palette, y: y, width: width)
        }
        if let issue = panel.issue {
            let lbl = makeLabel(issue, size: 11, weight: .semibold, color: palette.warning)
            lbl.frame = NSRect(x: 66, y: y + 2, width: width - 66, height: 16)
            document.addSubview(lbl)
            y += 20
        }
        return y
    }

    private func addBrightnessRow(
        _ model: PickerModel,
        entry: DisplayLevel,
        palette: Palette,
        y: CGFloat,
        width: CGFloat
    ) -> CGFloat {
        let sun = NSImageView(frame: NSRect(x: 39, y: y + 6, width: 16, height: 16))
        sun.image = makeSymbolImage("sun.max", pointSize: 13, weight: .medium, color: palette.secondary)
        document.addSubview(sun)

        let sliderX: CGFloat = 66
        let readoutW: CGFloat = 44
        let sliderW = width + 8 - sliderX - readoutW - 16
        let slider = PatchbaySlider(palette: palette)
        slider.level = entry.level
        slider.frame = NSRect(x: sliderX, y: y, width: sliderW, height: 28)
        let uuid = entry.display.uuid
        let startLevel = entry.level
        slider.onDrag = { [weak self] val, finished in
            if finished {
                self?.onMsg?(.display(.finish(uuid: uuid, level: val, original: startLevel, cancelled: false)))
            } else {
                self?.onMsg?(.display(.preview(uuid: uuid, level: val)))
            }
        }
        document.addSubview(slider)

        let text = model.showShortcuts ? "⌘[ ⌘]" : "\(Int((entry.level * 100).rounded()))%"
        let ro = makeLabel(text, size: 11, weight: .medium, color: palette.secondary, alignment: .right)
        ro.frame = NSRect(x: width - readoutW, y: y + 7, width: readoutW, height: 14)
        document.addSubview(ro)
        return y + 28
    }

    private func addResolutionRow(
        _ entry: ScreenEntry,
        applying: Bool,
        palette: Palette,
        y: CGFloat,
        width: CGFloat
    ) -> CGFloat {
        let ico = NSImageView(frame: NSRect(x: 39, y: y + 6, width: 16, height: 16))
        ico.image = makeSymbolImage(entry.screen.builtin ? "laptopcomputer" : "display", pointSize: 12.5, weight: .medium, color: palette.secondary)
        document.addSubview(ico)

        let sliderX: CGFloat = 66
        let readoutW: CGFloat = 44
        let triggerW = width + 8 - sliderX - readoutW - 16
        if entry.modes.choices.isEmpty && entry.pending == nil {
            let lbl = makeLabel("Resolution unavailable", size: 11, weight: .medium, color: palette.secondary)
            lbl.frame = NSRect(x: sliderX, y: y + 7, width: width - sliderX, height: 14)
            document.addSubview(lbl)
            return y + 28
        }

        let title: String
        if let pending = entry.pending {
            title = entry.modes.choices.first(where: { $0.target.resolution == pending })?.title ?? pending.label
        } else {
            title = entry.modes.currentChoice?.title ?? entry.modes.current?.resolution.label ?? "Choose resolution"
        }
        let trigger = ResolutionTriggerView(title: title, disabled: applying, palette: palette)
        trigger.frame = NSRect(x: sliderX, y: y + 3, width: triggerW, height: 22)
        let uuid = entry.screen.uuid
        trigger.menuBuilder = { [weak self] in
            guard let self else { return nil }
            let menu = NSMenu()
            for choice in entry.modes.choices {
                let proxy = MenuActionProxy { [weak self] in
                    self?.onMsg?(.display(.choose(uuid: uuid, resolution: choice.target.resolution)))
                }
                self.menuProxies.append(proxy)
                let item = NSMenuItem(title: choice.title, action: #selector(MenuActionProxy.invoke(_:)), keyEquivalent: "")
                item.target = proxy
                item.state = choice.isCurrent ? .on : .off
                menu.addItem(item)
            }
            return menu
        }
        document.addSubview(trigger)

        let refresh = entry.pending != nil ? "…" : (entry.modes.current.map { refreshLabel($0.refreshMHz) } ?? "")
        let ro = makeLabel(refresh, size: 11, weight: .medium, color: palette.secondary, alignment: .right)
        ro.frame = NSRect(x: width - readoutW, y: y + 7, width: readoutW, height: 14)
        document.addSubview(ro)
        return y + 28
    }

    private func addSettingsSection(_ model: PickerModel, palette: Palette, y startY: CGFloat, width: CGFloat) -> CGFloat {
        var y = addDisclosure(
            "Settings",
            expanded: model.settingsOpen,
            hint: model.showShortcuts ? "⌘," : nil,
            palette: palette,
            y: startY,
            width: width
        ) { [weak self] in
            self?.onMsg?(.toggleSettings)
        }
        guard model.settingsOpen else { return y }

        y = addHeading("Appearance", palette: palette, y: y, width: width)
        y = addSegmentedRow(model.priorities.menuBarIcon, palette: palette, y: y, width: width)
        y = addOpacityRow(model, palette: palette, y: y, width: width)
        y = addSwitchRow("Compact rows", titleSize: 13, isOn: model.priorities.compactRows, palette: palette, y: y, width: width) { [weak self] in
            self?.onMsg?(.setting(.compactRows))
        }

        y += 4
        y = addSeparator(palette: palette, y: y, width: width)
        y += 4

        y = addHeading("Behaviour", palette: palette, y: y, width: width)
        let loginOn = model.loginItemStatus == .enabled
        y = addSwitchRow("Open at login", titleSize: 13, isOn: loginOn, palette: palette, y: y, width: width) { [weak self] in
            self?.onMsg?(.setting(.openAtLogin(!loginOn)))
        }
        if model.loginItemStatus == .requiresApproval {
            y = addWarningActionRow(
                "Allow Patchbay in Login Items",
                buttonTitle: "Open Login Items",
                palette: palette,
                y: y,
                width: width
            ) { [weak self] in
                self?.onMsg?(.openLoginItems)
            }
        }
        if let err = model.loginItemError {
            let lbl = makeLabel(err, size: 11, weight: .semibold, color: palette.warning)
            lbl.frame = NSRect(x: 16, y: y + 2, width: width - 16, height: 16)
            document.addSubview(lbl)
            y += 20
        }
        y = addSwitchRow(
            "Auto-switch by priority",
            titleSize: 13,
            isOn: model.priorities.automatic,
            trailing: model.showShortcuts ? "⌘T" : nil,
            palette: palette,
            y: y,
            width: width
        ) { [weak self] in self?.onMsg?(.setting(.automatic)) }
        y = addSwitchRow(
            "Skip built-in mic when lid is closed",
            titleSize: 13,
            isOn: model.priorities.skipClosedLidMic,
            palette: palette,
            y: y,
            width: width
        ) { [weak self] in self?.onMsg?(.setting(.skipClosedLidMic)) }
        y = addSwitchRow(
            "Bluetooth disconnection",
            titleSize: 13,
            isOn: model.priorities.bluetoothDisconnection,
            palette: palette,
            y: y,
            width: width
        ) { [weak self] in self?.onMsg?(.setting(.bluetoothDisconnection)) }
        y = addSwitchRow(
            "Hardware keys control the display",
            titleSize: 13,
            isOn: model.priorities.hardwareKeys,
            palette: palette,
            y: y,
            width: width
        ) { [weak self] in self?.onMsg?(.setting(.hardwareKeys)) }
        if model.priorities.hardwareKeys {
            switch model.keyAccess {
            case .needed:
                y = addWarningActionRow(
                    "Needs Accessibility access",
                    buttonTitle: "Allow in System Settings",
                    palette: palette,
                    y: y,
                    width: width
                ) { [weak self] in
                    self?.onMsg?(.allowHardwareKeys)
                }
            case .failed(let err):
                let lbl = makeLabel(err, size: 11, weight: .semibold, color: palette.warning)
                lbl.frame = NSRect(x: 24, y: y + 2, width: width - 24, height: 16)
                document.addSubview(lbl)
                y += 20
            case .off, .active:
                break
            }
        }

        y += 4
        y = addSeparator(palette: palette, y: y, width: width)
        y += 4

        y = addHeading("Activity alerts", palette: palette, y: y, width: width)
        y = addSwitchRow(
            "Microphone activity",
            titleSize: 13,
            isOn: model.priorities.notifyInput,
            trailing: model.showShortcuts ? "⌘I" : nil,
            palette: palette,
            y: y,
            width: width
        ) { [weak self] in self?.onMsg?(.setting(.inputAlert)) }
        y = addSwitchRow(
            "Audio output activity",
            titleSize: 13,
            isOn: model.priorities.notifyOutput,
            trailing: model.showShortcuts ? "⌘O" : nil,
            palette: palette,
            y: y,
            width: width
        ) { [weak self] in self?.onMsg?(.setting(.outputAlert)) }

        y += 4
        y = addSeparator(palette: palette, y: y, width: width)
        y += 4

        if !model.devices.isEmpty {
            y = addVisibilitySection(model, palette: palette, y: y, width: width)
        }
        y = addShortcutsSection(model, palette: palette, y: y, width: width)

        let ver = makeLabel(model.version, size: 11, weight: .regular, color: palette.tertiary, alignment: .right)
        ver.frame = NSRect(x: 16, y: y + 5, width: width - 16, height: 14)
        document.addSubview(ver)
        return y + 24
    }

    private func addSegmentedRow(_ current: MenuBarIcon, palette: Palette, y: CGFloat, width: CGFloat) -> CGFloat {
        let lbl = makeLabel("Menu bar icon", size: 13, weight: .regular, color: palette.label)
        lbl.frame = NSRect(x: 16, y: y + 6, width: 140, height: 16)
        document.addSubview(lbl)

        let well = FlippedView()
        well.wantsLayer = true
        well.layer?.cornerRadius = 7
        well.layer?.cornerCurve = .continuous
        well.layer?.backgroundColor = palette.well.cgColor

        let outW: CGFloat = 94
        let defW: CGFloat = 56
        let segW = outW + defW + 6
        well.frame = NSRect(x: width - segW, y: y + 2, width: segW, height: 24)
        for (mode, title, x, sw) in [(MenuBarIcon.output, "Output device", CGFloat(2), outW), (.fixed, "Default", outW + 4, defW)] {
            let sel = current == mode
            let btn = HoverRowView(cornerRadius: 5)
            btn.frame = NSRect(x: x, y: 2, width: sw, height: 20)
            btn.normalColor = sel ? palette.segActive : .clear
            btn.hoverColor = sel ? palette.segActive : palette.hover
            btn.pressColor = palette.press
            btn.layer?.backgroundColor = btn.normalColor.cgColor
            if sel {
                btn.shadow = NSShadow()
                btn.layer?.shadowColor = NSColor.black.withAlphaComponent(0.2).cgColor
                btn.layer?.shadowOpacity = 1
                btn.layer?.shadowRadius = 1.5
                btn.layer?.shadowOffset = CGSize(width: 0, height: -0.5)
            }
            btn.onPress = { [weak self] in self?.onMsg?(.setting(.menuBarIcon(mode))) }
            let cap = makeLabel(title, size: 12, weight: .medium, color: sel ? palette.label : palette.secondary, alignment: .center)
            cap.frame = NSRect(x: 0, y: 2.5, width: sw, height: 15)
            btn.addSubview(cap)
            well.addSubview(btn)
        }
        document.addSubview(well)
        return y + 28
    }

    private func addOpacityRow(_ model: PickerModel, palette: Palette, y: CGFloat, width: CGFloat) -> CGFloat {
        let dark = palette.dark
        let pct = model.panelOpacity.percent(dark: dark)
        let lo = PanelOpacity.min.percent(dark: dark)
        let hi = PanelOpacity.max.percent(dark: dark)
        let span = Float(hi - lo)
        let frac = Float(pct - lo) / span

        let lbl = makeLabel("Panel opacity", size: 13, weight: .regular, color: palette.label)
        lbl.frame = NSRect(x: 16, y: y + 6, width: 88, height: 16)
        document.addSubview(lbl)

        let sliderX: CGFloat = 110
        let readoutW: CGFloat = 38
        let sliderW = width - sliderX - readoutW - 8
        let slider = PatchbaySlider(palette: palette)
        slider.level = frac
        slider.isEnabled = !palette.reducedTransparency
        slider.frame = NSRect(x: sliderX, y: y, width: sliderW, height: 28)
        slider.onDrag = { [weak self] r, finished in
            let nextPct = lo + Int32((r * span).rounded())
            let op = PanelOpacity.fromPercent(nextPct, dark: dark)
            self?.onMsg?(finished ? .setting(.panelOpacity(op)) : .previewOpacity(op))
        }
        document.addSubview(slider)

        let ro = makeLabel("\(pct)%", size: 11, weight: .medium, color: palette.secondary, alignment: .right)
        ro.frame = NSRect(x: width - readoutW, y: y + 7, width: readoutW, height: 14)
        document.addSubview(ro)
        return y + 28
    }

    private func addWarningActionRow(
        _ message: String,
        buttonTitle: String,
        palette: Palette,
        y: CGFloat,
        width: CGFloat,
        action: @escaping () -> Void
    ) -> CGFloat {
        let btn = HoverRowView(cornerRadius: 5)
        btn.hoverColor = palette.hover
        btn.pressColor = palette.press
        btn.onPress = action
        let bLbl = makeLabel(buttonTitle, size: 11, weight: .semibold, color: palette.label, alignment: .center)
        let bw = bLbl.intrinsicContentSize.width + 12
        btn.frame = NSRect(x: width - bw, y: y + 2, width: bw, height: 22)
        bLbl.frame = NSRect(x: 0, y: 4, width: bw, height: 14)
        btn.addSubview(bLbl)
        document.addSubview(btn)

        let wLbl = makeLabel(message, size: 11, weight: .semibold, color: palette.warning)
        wLbl.frame = NSRect(x: 16, y: y + 6, width: btn.frame.minX - 24, height: 14)
        document.addSubview(wLbl)
        return y + 26
    }

    private func addVisibilitySection(_ model: PickerModel, palette: Palette, y startY: CGFloat, width: CGFloat) -> CGFloat {
        var y = addDisclosure("Visible devices", expanded: model.visibilityOpen, palette: palette, y: startY, width: width) { [weak self] in
            self?.onMsg?(.toggleVisibility)
        }
        guard model.visibilityOpen else { return y }
        var groups: [(String, [Device])] = []
        for dev in model.devices {
            if let idx = groups.firstIndex(where: { $0.0 == dev.name }) {
                groups[idx].1.append(dev)
            } else {
                groups.append((dev.name, [dev]))
            }
        }
        for (name, devs) in groups {
            let nameBtn = HoverRowView(cornerRadius: 5)
            nameBtn.hoverColor = palette.hover
            nameBtn.pressColor = palette.press
            nameBtn.onPress = { [weak self] in self?.onMsg?(.toggleVisibilityGroup(name)) }
            nameBtn.frame = NSRect(x: 16, y: y + 1, width: width - 74, height: 24)
            let lbl = makeLabel(name, size: 11.5, weight: .regular, color: palette.label)
            lbl.frame = NSRect(x: 8, y: 4.5, width: nameBtn.frame.width - 12, height: 15)
            nameBtn.addSubview(lbl)
            document.addSubview(nameBtn)

            for (colIdx, dir) in [Direction.input, Direction.output].enumerated() {
                guard let dev = devs.first(where: { $0.direction == dir }) else { continue }
                let vis = !model.priorities.isHidden(dev)
                let dKey = deviceKey(dev)
                let btn = HoverRowView(cornerRadius: 6)
                btn.hoverColor = palette.hover
                btn.pressColor = palette.press
                btn.onPress = { [weak self] in self?.onMsg?(.toggleVisibilityFor(dKey)) }
                let bx = width - (colIdx == 0 ? 54 : 24)
                btn.frame = NSRect(x: bx, y: y, width: 24, height: 26)
                let ico = NSImageView(frame: NSRect(x: 4.5, y: 5.5, width: 15, height: 15))
                ico.image = makeSymbolImage(
                    audioSymbolName(direction: dir, muted: !vis),
                    pointSize: 12.5,
                    weight: .medium,
                    color: vis ? palette.controlOn : palette.tertiary
                )
                btn.addSubview(ico)
                document.addSubview(btn)
            }
            y += 26
        }
        return y
    }

    private func addShortcutsSection(_ model: PickerModel, palette: Palette, y startY: CGFloat, width: CGFloat) -> CGFloat {
        var y = addDisclosure("Keyboard Shortcuts", expanded: model.shortcutsOpen, palette: palette, y: startY, width: width) { [weak self] in
            self?.onMsg?(.setting(.shortcuts))
        }
        guard model.shortcutsOpen else { return y }
        let items: [(String, String)] = [
            ("Select", "↑ ↓"),
            ("Switch list", "← →"),
            ("Switch / Connect", "↩"),
            ("Reorder", "⌘J ⌘K"),
            ("Mute output", "⌘M"),
            ("Output volume", "⌘− ⌘="),
            ("Brightness", "⌘[ ⌘]"),
            ("Auto-switch", "⌘T"),
            ("Microphone activity", "⌘I"),
            ("Audio output activity", "⌘O"),
            ("Settings", "⌘,"),
            ("Close", "esc")
        ]
        for (action, keys) in items {
            let left = makeLabel(action, size: 12, weight: .regular, color: palette.label)
            left.frame = NSRect(x: 24, y: y + 3.5, width: width - 90, height: 15)
            document.addSubview(left)
            let right = makeLabel(keys, size: 12, weight: .regular, color: palette.secondary, alignment: .right)
            right.frame = NSRect(x: width - 70, y: y + 3.5, width: 70, height: 15)
            document.addSubview(right)
            y += 22
        }
        return y
    }
}
