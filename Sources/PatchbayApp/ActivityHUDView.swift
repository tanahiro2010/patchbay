import AppKit
import PatchbayCore

@MainActor
final class ActivityHUDView: NSView {
    private let card: GlassCardView
    private let content = FlippedView()
    private let headless: Bool

    private(set) var contentHeight: CGFloat = 59

    init(headless: Bool) {
        self.headless = headless
        self.card = GlassCardView(cornerRadius: 16, headless: headless)
        super.init(frame: NSRect(x: 0, y: 0, width: PickerModel.activityWidth, height: 59))
        wantsLayer = true
        card.translatesAutoresizingMaskIntoConstraints = false
        addSubview(card)
        NSLayoutConstraint.activate([
            card.leadingAnchor.constraint(equalTo: leadingAnchor),
            card.trailingAnchor.constraint(equalTo: trailingAnchor),
            card.topAnchor.constraint(equalTo: topAnchor),
            card.bottomAnchor.constraint(equalTo: bottomAnchor)
        ])
        content.translatesAutoresizingMaskIntoConstraints = false
        card.bodyView.addSubview(content)
        NSLayoutConstraint.activate([
            content.leadingAnchor.constraint(equalTo: card.bodyView.leadingAnchor),
            content.trailingAnchor.constraint(equalTo: card.bodyView.trailingAnchor),
            content.topAnchor.constraint(equalTo: card.bodyView.topAnchor),
            content.bottomAnchor.constraint(equalTo: card.bodyView.bottomAnchor)
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    func render(_ popup: ActivityPopup, appearance: Appearance) {
        let palette = Palette(appearance: appearance, opacity: popup.panelOpacity, headless: headless)
        card.apply(palette: palette)
        self.appearance = NSAppearance(named: palette.dark ? .darkAqua : .aqua)
        content.subviews.forEach { $0.removeFromSuperview() }

        let w = PickerModel.activityWidth
        var y: CGFloat = 12
        let sections: [(String, String, Direction)] = [
            ("Microphone in use", popup.activity.input, .input),
            ("Audio output in use", popup.activity.output, .output)
        ].filter { !$0.1.isEmpty }

        for (idx, (title, names, dir)) in sections.enumerated() {
            if idx > 0 { y += 10 }
            let header = makeLabel(title, size: 11, weight: .semibold, color: palette.secondary)
            header.frame = NSRect(x: 12, y: y, width: w - 24, height: 14)
            content.addSubview(header)
            y += 17

            let disc = DeviceDiscView(
                size: 22,
                fillColor: palette.inUse,
                borderColor: nil,
                symbolName: audioSymbolName(direction: dir, muted: false),
                symbolColor: palette.onInUse,
                glyphSize: 11.5
            )
            disc.frame = NSRect(x: 12, y: y, width: 22, height: 22)
            content.addSubview(disc)

            let devLbl = makeLabel(names, size: 14, weight: .semibold, color: palette.label)
            devLbl.frame = NSRect(x: 42, y: y + 2, width: w - 54, height: 18)
            content.addSubview(devLbl)
            y += 22
        }
        y += 12
        contentHeight = max(y, 59)
        frame.size = NSSize(width: w, height: contentHeight)
    }
}
