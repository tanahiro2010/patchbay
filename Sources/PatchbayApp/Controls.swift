import AppKit
import PatchbayCore

@MainActor
final class FlippedView: NSView {
    override var isFlipped: Bool { true }
}

@MainActor
class HoverRowView: NSView {
    var normalColor: NSColor = .clear { didSet { refreshBackground() } }
    var hoverColor: NSColor = .clear
    var pressColor: NSColor = .clear
    var onPress: (() -> Void)?
    private var hovered = false
    private var pressed = false
    private var tracking: NSTrackingArea?

    override var isFlipped: Bool { true }

    init(cornerRadius: CGFloat = 8) {
        super.init(frame: .zero)
        wantsLayer = true
        layer?.cornerRadius = cornerRadius
        layer?.cornerCurve = .continuous
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let tracking { removeTrackingArea(tracking) }
        let area = NSTrackingArea(
            rect: bounds,
            options: [.mouseEnteredAndExited, .activeAlways, .inVisibleRect],
            owner: self,
            userInfo: nil
        )
        addTrackingArea(area)
        tracking = area
    }

    override func mouseEntered(with event: NSEvent) {
        hovered = true
        refreshBackground()
    }

    override func mouseExited(with event: NSEvent) {
        hovered = false
        pressed = false
        refreshBackground()
    }

    override func mouseDown(with event: NSEvent) {
        guard onPress != nil else { super.mouseDown(with: event); return }
        pressed = true
        refreshBackground()
    }

    override func mouseUp(with event: NSEvent) {
        guard let onPress else { super.mouseUp(with: event); return }
        let inside = bounds.contains(convert(event.locationInWindow, from: nil))
        pressed = false
        refreshBackground()
        if inside { onPress() }
    }

    private func refreshBackground() {
        let color = pressed ? pressColor : (hovered ? hoverColor : normalColor)
        layer?.backgroundColor = color.cgColor
    }
}

@MainActor
final class PatchbaySlider: NSControl {
    var level: Float? = 0.5 { didSet { needsDisplay = true } }
    var muted: Bool = false { didSet { needsDisplay = true } }
    var palette: Palette
    var onDrag: ((Float, Bool) -> Void)?
    private var dragOriginal: Float = 0

    init(palette: Palette) {
        self.palette = palette
        super.init(frame: .zero)
        setAccessibilityRole(.slider)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    override var acceptsFirstResponder: Bool { isEnabled }

    override func draw(_ dirtyRect: NSRect) {
        let knob: CGFloat = 16
        let trackH: CGFloat = 6
        let trackY = (bounds.height - trackH) * 0.5
        let trackRect = NSRect(x: 0, y: trackY, width: bounds.width, height: trackH)
        let alpha: CGFloat = isEnabled ? 1.0 : 0.5
        palette.well.withAlphaComponent(palette.well.alphaComponent * alpha).setFill()
        NSBezierPath(roundedRect: trackRect, xRadius: trackH * 0.5, yRadius: trackH * 0.5).fill()

        guard let level else { return }
        let clamped = CGFloat(min(max(level, 0), 1))
        let travel = max(bounds.width - knob, 1)
        let knobX = travel * clamped
        let fillW = min(max(knobX + knob * 0.5, trackH), bounds.width)
        let fillRect = NSRect(x: 0, y: trackY, width: fillW, height: trackH)
        let fillColor = muted ? palette.tertiary : palette.label
        fillColor.withAlphaComponent(alpha).setFill()
        NSBezierPath(roundedRect: fillRect, xRadius: trackH * 0.5, yRadius: trackH * 0.5).fill()

        let knobRect = NSRect(x: knobX, y: (bounds.height - knob) * 0.5, width: knob, height: knob)
        NSGraphicsContext.saveGraphicsState()
        let shadow = NSShadow()
        shadow.shadowColor = NSColor.black.withAlphaComponent(palette.dark ? 0.30 : 0.20)
        shadow.shadowOffset = NSSize(width: 0, height: -0.5)
        shadow.shadowBlurRadius = 2.0
        shadow.set()
        NSColor.white.withAlphaComponent(alpha).setFill()
        NSBezierPath(ovalIn: knobRect).fill()
        NSGraphicsContext.restoreGraphicsState()

        if !palette.dark {
            NSColor.black.withAlphaComponent(0.10 * alpha).setStroke()
            let stroke = NSBezierPath(ovalIn: knobRect.insetBy(dx: 0.25, dy: 0.25))
            stroke.lineWidth = 0.5
            stroke.stroke()
        }
    }

    private func valueFor(event: NSEvent) -> Float {
        let pt = convert(event.locationInWindow, from: nil)
        let knob: CGFloat = 16
        let travel = max(bounds.width - knob, 1)
        return Float(min(max((pt.x - knob * 0.5) / travel, 0), 1))
    }

    override func mouseDown(with event: NSEvent) {
        guard isEnabled else { return }
        dragOriginal = level ?? 0
        let val = valueFor(event: event)
        level = val
        onDrag?(val, false)
    }

    override func mouseDragged(with event: NSEvent) {
        guard isEnabled else { return }
        let val = valueFor(event: event)
        level = val
        onDrag?(val, false)
    }

    override func mouseUp(with event: NSEvent) {
        guard isEnabled else { return }
        let val = valueFor(event: event)
        level = val
        onDrag?(val, true)
    }
}

@MainActor
final class PatchbaySwitch: NSView {
    var isOn: Bool { didSet { needsDisplay = true } }
    var palette: Palette { didSet { needsDisplay = true } }
    var onToggle: (() -> Void)?

    init(isOn: Bool, palette: Palette) {
        self.isOn = isOn
        self.palette = palette
        super.init(frame: NSRect(x: 0, y: 0, width: 32, height: 18))
        setAccessibilityRole(.checkBox)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    override var intrinsicContentSize: NSSize { NSSize(width: 32, height: 18) }

    override func draw(_ dirtyRect: NSRect) {
        let track = NSRect(x: 0, y: 0, width: 32, height: 18)
        (isOn ? palette.controlOn : palette.well).setFill()
        NSBezierPath(roundedRect: track, xRadius: 9, yRadius: 9).fill()

        let thumbX: CGFloat = isOn ? 16 : 2
        let thumbRect = NSRect(x: thumbX, y: 2, width: 14, height: 14)
        NSGraphicsContext.saveGraphicsState()
        let shadow = NSShadow()
        shadow.shadowColor = NSColor.black.withAlphaComponent(palette.dark ? 0.30 : 0.20)
        shadow.shadowOffset = NSSize(width: 0, height: -0.5)
        shadow.shadowBlurRadius = 2.0
        shadow.set()
        NSColor.white.setFill()
        NSBezierPath(ovalIn: thumbRect).fill()
        NSGraphicsContext.restoreGraphicsState()

        if !palette.dark {
            NSColor.black.withAlphaComponent(0.10).setStroke()
            let stroke = NSBezierPath(ovalIn: thumbRect.insetBy(dx: 0.25, dy: 0.25))
            stroke.lineWidth = 0.5
            stroke.stroke()
        }
    }

    override func mouseUp(with event: NSEvent) {
        if bounds.contains(convert(event.locationInWindow, from: nil)) {
            onToggle?()
        }
    }
}

@MainActor
final class DeviceDiscView: NSView {
    private let size: CGFloat
    private let fillColor: NSColor?
    private let borderColor: NSColor?
    private let symbolName: String
    private let symbolColor: NSColor
    private let glyphSize: CGFloat

    init(
        size: CGFloat,
        fillColor: NSColor?,
        borderColor: NSColor?,
        symbolName: String,
        symbolColor: NSColor,
        glyphSize: CGFloat
    ) {
        self.size = size
        self.fillColor = fillColor
        self.borderColor = borderColor
        self.symbolName = symbolName
        self.symbolColor = symbolColor
        self.glyphSize = glyphSize
        super.init(frame: NSRect(x: 0, y: 0, width: size, height: size))
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    override func draw(_ dirtyRect: NSRect) {
        let circle = NSRect(x: 0, y: 0, width: size, height: size)
        if let fillColor {
            fillColor.setFill()
            NSBezierPath(ovalIn: circle).fill()
        }
        if let borderColor {
            borderColor.setStroke()
            let stroke = NSBezierPath(ovalIn: circle.insetBy(dx: 0.5, dy: 0.5))
            stroke.lineWidth = 1
            stroke.stroke()
        }
        if let img = makeSymbolImage(symbolName, pointSize: glyphSize, weight: .medium, color: symbolColor) {
            let iw = img.size.width
            let ih = img.size.height
            img.draw(in: NSRect(x: (size - iw) * 0.5, y: (size - ih) * 0.5, width: iw, height: ih))
        }
    }
}

@MainActor
final class DeviceRowView: NSView {
    let rowKey: String
    let direction: Direction
    var onClick: ((Int) -> Void)?
    var onContextMenu: (() -> NSMenu?)?
    var onDragEvent: ((NSPoint, Bool, Bool) -> Void)?
    private var normalColor: NSColor
    private var hoverColor: NSColor
    private var pressColor: NSColor
    private var hovered = false
    private var dragging = false
    private var mouseDownPoint: NSPoint = .zero
    private var tracking: NSTrackingArea?
    private let dropIndicator = NSView()

    override var isFlipped: Bool { true }

    init(
        device: Device,
        rank: Int,
        selected: Bool,
        state: RowState,
        hidden: Bool,
        compact: Bool,
        showShortcuts: Bool,
        dropAfter: Bool?,
        palette: Palette
    ) {
        self.rowKey = deviceKey(device)
        self.direction = device.direction
        self.normalColor = selected ? palette.selected : .clear
        self.hoverColor = selected ? palette.selected : palette.hover
        self.pressColor = palette.press
        let h: CGFloat = compact ? 24 : 28
        super.init(frame: NSRect(x: 0, y: 0, width: PickerModel.panelWidth - 16, height: h))
        wantsLayer = true
        layer?.cornerRadius = 8
        layer?.cornerCurve = .continuous
        layer?.backgroundColor = normalColor.cgColor
        if selected && palette.increasedContrast {
            layer?.borderWidth = 1
            layer?.borderColor = palette.label.withAlphaComponent(0.35).cgColor
        }

        let rankField = makeLabel(
            "\(rank)",
            size: 11,
            weight: .medium,
            color: selected ? palette.secondary : palette.tertiary,
            alignment: .right
        )
        rankField.frame = NSRect(x: 8, y: (h - 14) * 0.5, width: 14, height: 14)
        addSubview(rankField)

        let discSize: CGFloat = compact ? 18 : 22
        let glyphSize: CGFloat = compact ? 9.5 : 11
        let discFill: NSColor?
        let discBorder: NSColor?
        let discIcon: String
        let discColor: NSColor
        if device.active {
            discFill = palette.inUse
            discBorder = nil
            discIcon = DeviceKind.of(device).symbolName(direction: device.direction)
            discColor = palette.onInUse
        } else {
            switch state {
            case .failed:
                discFill = nil
                discBorder = palette.warning.withAlphaComponent(0.6)
                discIcon = "exclamationmark"
                discColor = palette.warning
            case .disconnected:
                discFill = nil
                discBorder = palette.ring
                discIcon = DeviceKind.of(device).symbolName(direction: device.direction)
                discColor = palette.tertiary
            case .connecting:
                discFill = nil
                discBorder = palette.ring
                discIcon = "ellipsis"
                discColor = palette.secondary
            case .disconnecting:
                discFill = palette.well
                discBorder = nil
                discIcon = "ellipsis"
                discColor = palette.secondary
            case .lidClosed:
                discFill = palette.well
                discBorder = nil
                discIcon = DeviceKind.of(device).symbolName(direction: device.direction)
                discColor = palette.tertiary
            case .idle, .inUse:
                discFill = palette.well
                discBorder = nil
                discIcon = DeviceKind.of(device).symbolName(direction: device.direction)
                discColor = palette.secondary
            }
        }
        let disc = DeviceDiscView(
            size: discSize,
            fillColor: discFill,
            borderColor: discBorder,
            symbolName: discIcon,
            symbolColor: discColor,
            glyphSize: glyphSize
        )
        let discX: CGFloat = 28 + (22 - discSize) * 0.5
        disc.frame = NSRect(x: discX, y: (h - discSize) * 0.5, width: discSize, height: discSize)
        addSubview(disc)

        var trailingText: String?
        var trailingColor = palette.secondary
        var trailingWeight: NSFont.Weight = .medium
        switch state {
        case .failed(let action, _):
            trailingText = action == .disconnect ? "Couldn't disconnect" : "Couldn't connect"
            trailingColor = palette.warning
            trailingWeight = .semibold
        case .connecting:
            trailingText = "Connecting…"
            trailingColor = palette.label
        case .disconnecting:
            trailingText = "Disconnecting…"
            trailingColor = palette.label
        case .lidClosed:
            trailingText = "Lid closed"
            trailingColor = palette.tertiary
        default:
            if hidden {
                trailingText = "Hidden"
                trailingColor = palette.tertiary
            } else if selected && showShortcuts {
                trailingText = "⌘J ⌘K"
                trailingColor = palette.secondary
            }
        }

        let totalW = PickerModel.panelWidth - 16
        var nameRight = totalW - 8
        if let trailingText {
            let field = makeLabel(trailingText, size: 11, weight: trailingWeight, color: trailingColor, alignment: .right)
            let fit = min(field.intrinsicContentSize.width + 4, 120)
            field.frame = NSRect(x: totalW - 8 - fit, y: (h - 14) * 0.5, width: fit, height: 14)
            addSubview(field)
            nameRight = field.frame.minX - 6
        }

        let nameColor: NSColor
        switch state {
        case .lidClosed where !selected && !device.active: nameColor = palette.tertiary
        case .lidClosed where !device.active: nameColor = palette.secondary
        default: nameColor = device.available ? palette.label : palette.secondary
        }
        let nameField = makeLabel(
            device.name,
            size: 11.5,
            weight: device.active ? .semibold : .regular,
            color: nameColor
        )
        nameField.frame = NSRect(x: 58, y: (h - 15) * 0.5, width: max(nameRight - 58, 40), height: 15)
        addSubview(nameField)

        if let dropAfter {
            dropIndicator.wantsLayer = true
            dropIndicator.layer?.backgroundColor = palette.label.withAlphaComponent(0.7).cgColor
            dropIndicator.layer?.cornerRadius = 1
            dropIndicator.frame = NSRect(x: 58, y: dropAfter ? h - 2 : 0, width: totalW - 66, height: 2)
            addSubview(dropIndicator)
        }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let tracking { removeTrackingArea(tracking) }
        let area = NSTrackingArea(
            rect: bounds,
            options: [.mouseEnteredAndExited, .activeAlways, .inVisibleRect],
            owner: self,
            userInfo: nil
        )
        addTrackingArea(area)
        tracking = area
    }

    override func mouseEntered(with event: NSEvent) {
        hovered = true
        layer?.backgroundColor = hoverColor.cgColor
    }

    override func mouseExited(with event: NSEvent) {
        hovered = false
        layer?.backgroundColor = normalColor.cgColor
    }

    override func mouseDown(with event: NSEvent) {
        mouseDownPoint = event.locationInWindow
        dragging = false
        layer?.backgroundColor = pressColor.cgColor
        if event.clickCount >= 2 {
            onClick?(event.clickCount)
        }
    }

    override func mouseDragged(with event: NSEvent) {
        let dy = abs(event.locationInWindow.y - mouseDownPoint.y)
        if dy > 4 { dragging = true }
        if dragging {
            onDragEvent?(event.locationInWindow, false, false)
        }
    }

    override func mouseUp(with event: NSEvent) {
        layer?.backgroundColor = (hovered ? hoverColor : normalColor).cgColor
        if dragging {
            dragging = false
            onDragEvent?(event.locationInWindow, true, false)
            return
        }
        if event.clickCount == 1 && bounds.contains(convert(event.locationInWindow, from: nil)) {
            onClick?(1)
        }
    }

    override func rightMouseDown(with event: NSEvent) {
        guard let menu = onContextMenu?() else { return }
        NSMenu.popUpContextMenu(menu, with: event, for: self)
    }
}

@MainActor
final class ResolutionTriggerView: HoverRowView {
    var menuBuilder: (() -> NSMenu?)?

    init(title: String, disabled: Bool, palette: Palette) {
        super.init(cornerRadius: 5)
        normalColor = palette.well
        hoverColor = palette.hover
        pressColor = palette.press
        alphaValue = disabled ? 0.5 : 1.0
        layer?.backgroundColor = normalColor.cgColor

        let label = makeLabel(title, size: 12, weight: .medium, color: palette.label)
        label.translatesAutoresizingMaskIntoConstraints = false
        addSubview(label)

        let chev = NSImageView()
        chev.image = makeSymbolImage("chevron.up.chevron.down", pointSize: 9.5, weight: .medium, color: palette.secondary)
        chev.translatesAutoresizingMaskIntoConstraints = false
        addSubview(chev)

        NSLayoutConstraint.activate([
            label.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 8),
            label.centerYAnchor.constraint(equalTo: centerYAnchor),
            label.trailingAnchor.constraint(lessThanOrEqualTo: chev.leadingAnchor, constant: -6),
            chev.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -8),
            chev.centerYAnchor.constraint(equalTo: centerYAnchor),
            chev.widthAnchor.constraint(equalToConstant: 12),
            chev.heightAnchor.constraint(equalToConstant: 12)
        ])

        if !disabled {
            onPress = { [weak self] in
                guard let self, let menu = self.menuBuilder?() else { return }
                menu.popUp(positioning: nil, at: NSPoint(x: 0, y: self.bounds.height + 2), in: self)
            }
        }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }
}

@MainActor
final class MenuActionProxy: NSObject {
    let actionBlock: () -> Void
    init(_ block: @escaping () -> Void) { self.actionBlock = block }
    @objc func invoke(_ sender: Any?) { actionBlock() }
}
