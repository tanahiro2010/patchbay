import AppKit
import PatchbayCore

@MainActor
struct Palette {
    let label: NSColor
    let secondary: NSColor
    let tertiary: NSColor
    let separator: NSColor
    let well: NSColor
    let ring: NSColor
    let hover: NSColor
    let selected: NSColor
    let press: NSColor
    let inUse: NSColor
    let onInUse: NSColor
    let controlOn: NSColor
    let warning: NSColor
    let frost: NSColor
    let edge: NSColor
    let segActive: NSColor
    let dark: Bool
    let increasedContrast: Bool
    let reducedTransparency: Bool
    let reducedMotion: Bool

    static func srgb(_ hex: UInt32, alpha: CGFloat = 1.0) -> NSColor {
        let r = CGFloat((hex >> 16) & 0xFF) / 255.0
        let g = CGFloat((hex >> 8) & 0xFF) / 255.0
        let b = CGFloat(hex & 0xFF) / 255.0
        return NSColor(srgbRed: r, green: g, blue: b, alpha: alpha)
    }

    init(appearance: Appearance, opacity: PanelOpacity, headless: Bool) {
        let dark = appearance.dark
        let contrast = appearance.increasedContrast
        let reduced = appearance.reducedTransparency
        let label = Self.srgb(dark ? 0xF5F5F7 : 0x1D1D1F)
        let secondary = Self.srgb(dark ? 0xC4C4CA : 0x4B4B52)
        let tertiary = Self.srgb(dark ? 0x9C9CA3 : 0x6E6E75)
        let ink = dark ? NSColor.white : NSColor.black
        let accent = Self.srgb(dark ? 0x0A84FF : 0x007AFF)
        let frost: NSColor
        if reduced {
            frost = Self.srgb(dark ? 0x1E1E22 : 0xF6F6F8)
        } else if headless {
            frost = Self.srgb(dark ? 0x2A2A2E : 0xECECEF)
        } else {
            let pct = CGFloat(opacity.percent(dark: dark)) / 100.0
            let alpha = min(pct + (contrast ? 0.15 : 0.0), 1.0)
            frost = Self.srgb(dark ? 0x1E1E22 : 0xF6F6F8, alpha: alpha)
        }
        self.label = label
        self.secondary = contrast ? label : secondary
        self.tertiary = contrast ? secondary : tertiary
        self.separator = ink.withAlphaComponent(contrast ? (dark ? 0.25 : 0.20) : (dark ? 0.10 : 0.09))
        self.well = ink.withAlphaComponent(dark ? 0.12 : 0.07)
        self.ring = contrast ? label : ink.withAlphaComponent(dark ? 0.24 : 0.20)
        self.hover = ink.withAlphaComponent(dark ? 0.07 : 0.045)
        self.selected = ink.withAlphaComponent(contrast ? (dark ? 0.22 : 0.14) : (dark ? 0.14 : 0.08))
        self.press = ink.withAlphaComponent(dark ? 0.20 : 0.12)
        self.inUse = accent
        self.onInUse = .white
        self.controlOn = accent
        self.warning = Self.srgb(dark ? 0xFFA50A : 0xB42D00)
        self.frost = frost
        self.edge = ink.withAlphaComponent(dark ? 0.10 : 0.08)
        self.segActive = dark ? NSColor.white.withAlphaComponent(0.22) : .white
        self.dark = dark
        self.increasedContrast = contrast
        self.reducedTransparency = reduced
        self.reducedMotion = appearance.reducedMotion
    }
}

@MainActor
final class GlassCardView: NSView {
    private var glassBackdrop: NSView?
    private let frostView = NSView()
    let bodyView = NSView()
    private let cornerRadius: CGFloat
    private let headless: Bool

    init(cornerRadius: CGFloat, headless: Bool) {
        self.cornerRadius = cornerRadius
        self.headless = headless
        super.init(frame: .zero)
        wantsLayer = true
        if headless {
            layer?.cornerRadius = cornerRadius
            layer?.cornerCurve = .continuous
            layer?.masksToBounds = true
        }

        let host = NSView()
        host.autoresizingMask = [.width, .height]
        host.wantsLayer = true
        host.layer?.cornerRadius = cornerRadius
        host.layer?.cornerCurve = .continuous
        host.layer?.masksToBounds = true

        frostView.wantsLayer = true
        frostView.layer?.cornerRadius = cornerRadius
        frostView.layer?.cornerCurve = .continuous
        frostView.layer?.borderWidth = 1
        frostView.translatesAutoresizingMaskIntoConstraints = false
        host.addSubview(frostView)
        NSLayoutConstraint.activate([
            frostView.leadingAnchor.constraint(equalTo: host.leadingAnchor),
            frostView.trailingAnchor.constraint(equalTo: host.trailingAnchor),
            frostView.topAnchor.constraint(equalTo: host.topAnchor),
            frostView.bottomAnchor.constraint(equalTo: host.bottomAnchor)
        ])

        bodyView.translatesAutoresizingMaskIntoConstraints = false
        host.addSubview(bodyView)
        NSLayoutConstraint.activate([
            bodyView.leadingAnchor.constraint(equalTo: host.leadingAnchor),
            bodyView.trailingAnchor.constraint(equalTo: host.trailingAnchor),
            bodyView.topAnchor.constraint(equalTo: host.topAnchor),
            bodyView.bottomAnchor.constraint(equalTo: host.bottomAnchor)
        ])

        if !headless {
            if #available(macOS 26.0, *) {
                let glass = NSGlassEffectView()
                glass.cornerRadius = cornerRadius
                glass.style = .regular
                glass.contentView = host
                glass.translatesAutoresizingMaskIntoConstraints = false
                addSubview(glass)
                NSLayoutConstraint.activate([
                    glass.leadingAnchor.constraint(equalTo: leadingAnchor),
                    glass.trailingAnchor.constraint(equalTo: trailingAnchor),
                    glass.topAnchor.constraint(equalTo: topAnchor),
                    glass.bottomAnchor.constraint(equalTo: bottomAnchor)
                ])
                glassBackdrop = glass
            } else {
                let effect = NSVisualEffectView()
                effect.material = .popover
                effect.blendingMode = .behindWindow
                effect.state = .active
                effect.wantsLayer = true
                effect.layer?.cornerRadius = cornerRadius
                effect.layer?.cornerCurve = .continuous
                effect.layer?.masksToBounds = true
                effect.translatesAutoresizingMaskIntoConstraints = false
                addSubview(effect)
                NSLayoutConstraint.activate([
                    effect.leadingAnchor.constraint(equalTo: leadingAnchor),
                    effect.trailingAnchor.constraint(equalTo: trailingAnchor),
                    effect.topAnchor.constraint(equalTo: topAnchor),
                    effect.bottomAnchor.constraint(equalTo: bottomAnchor)
                ])
                host.translatesAutoresizingMaskIntoConstraints = false
                effect.addSubview(host)
                NSLayoutConstraint.activate([
                    host.leadingAnchor.constraint(equalTo: effect.leadingAnchor),
                    host.trailingAnchor.constraint(equalTo: effect.trailingAnchor),
                    host.topAnchor.constraint(equalTo: effect.topAnchor),
                    host.bottomAnchor.constraint(equalTo: effect.bottomAnchor)
                ])
                glassBackdrop = effect
            }
        } else {
            host.translatesAutoresizingMaskIntoConstraints = false
            addSubview(host)
            NSLayoutConstraint.activate([
                host.leadingAnchor.constraint(equalTo: leadingAnchor),
                host.trailingAnchor.constraint(equalTo: trailingAnchor),
                host.topAnchor.constraint(equalTo: topAnchor),
                host.bottomAnchor.constraint(equalTo: bottomAnchor)
            ])
        }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    func apply(palette: Palette) {
        let targetAppearance = NSAppearance(named: palette.dark ? .darkAqua : .aqua)
        appearance = targetAppearance
        glassBackdrop?.appearance = targetAppearance
        frostView.layer?.backgroundColor = palette.frost.cgColor
        frostView.layer?.borderColor = palette.edge.cgColor
    }
}

@MainActor
func makeSymbolImage(_ name: String, pointSize: CGFloat, weight: NSFont.Weight = .medium, color: NSColor) -> NSImage? {
    let config = NSImage.SymbolConfiguration(pointSize: pointSize, weight: weight)
        .applying(NSImage.SymbolConfiguration(paletteColors: [color]))
    return NSImage(systemSymbolName: name, accessibilityDescription: nil)?
        .withSymbolConfiguration(config)
}

@MainActor
func makeLabel(
    _ text: String,
    size: CGFloat,
    weight: NSFont.Weight = .regular,
    color: NSColor,
    alignment: NSTextAlignment = .left
) -> NSTextField {
    let field = NSTextField(labelWithString: text)
    field.font = .systemFont(ofSize: size, weight: weight)
    field.textColor = color
    field.alignment = alignment
    field.lineBreakMode = .byTruncatingTail
    field.maximumNumberOfLines = 1
    field.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
    return field
}
