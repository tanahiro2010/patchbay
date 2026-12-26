import AppKit
import PatchbayCore

@MainActor
final class TrayController: NSObject {
    private let statusItem: NSStatusItem
    private var currentGlyph: TrayGlyph?
    private var currentTooltip: String?
    var onToggle: ((ClickPoint?) -> Void)?
    var onOpen: (() -> Void)?
    var onQuit: (() -> Void)?

    override init() {
        self.statusItem = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
        super.init()
        if let button = statusItem.button {
            button.image = Self.makeIcon(.mark)
            button.toolTip = PatchbayConstants.title
            button.target = self
            button.action = #selector(handleClick(_:))
            button.sendAction(on: [.leftMouseUp, .rightMouseUp])
        }
    }

    func update(glyph: TrayGlyph, tooltip: String) {
        if currentGlyph != glyph {
            statusItem.button?.image = Self.makeIcon(glyph)
            currentGlyph = glyph
        }
        if currentTooltip != tooltip {
            statusItem.button?.toolTip = tooltip
            currentTooltip = tooltip
        }
    }

    var anchorFrame: NSRect? {
        statusItem.button?.window?.frame
    }

    @objc private func handleClick(_ sender: Any?) {
        let event = NSApp.currentEvent
        if let event, event.type == .rightMouseUp || event.modifierFlags.contains(.control) {
            let menu = NSMenu(title: PatchbayConstants.title)
            let openItem = NSMenuItem(title: "Open Patchbay", action: #selector(handleOpen), keyEquivalent: "")
            openItem.target = self
            menu.addItem(openItem)
            menu.addItem(.separator())
            let quitItem = NSMenuItem(title: "Quit Patchbay", action: #selector(handleQuit), keyEquivalent: "q")
            quitItem.target = self
            menu.addItem(quitItem)
            statusItem.menu = menu
            statusItem.button?.performClick(nil)
            statusItem.menu = nil
            return
        }
        let loc = NSEvent.mouseLocation
        onToggle?(ClickPoint(x: loc.x, y: loc.y))
    }

    @objc private func handleOpen() {
        onOpen?()
    }

    @objc private func handleQuit() {
        onQuit?()
    }

    private static func makeIcon(_ glyph: TrayGlyph) -> NSImage {
        switch glyph {
        case .mark:
            let img = NSImage(size: NSSize(width: 18, height: 18), flipped: false) { _ in
                NSColor.black.setFill()
                let heights: [CGFloat] = [5, 9, 14, 9, 5]
                for (i, h) in heights.enumerated() {
                    let x = 2 + CGFloat(i) * 3
                    let y = (18 - h) * 0.5
                    NSBezierPath(roundedRect: NSRect(x: x, y: y, width: 2, height: h), xRadius: 1, yRadius: 1).fill()
                }
                return true
            }
            img.isTemplate = true
            return img
        case .kind(let kind):
            let name = kind.symbolName(direction: .output)
            let cfg = NSImage.SymbolConfiguration(pointSize: 14, weight: .medium)
            guard let img = NSImage(systemSymbolName: name, accessibilityDescription: PatchbayConstants.title)?
                .withSymbolConfiguration(cfg) else {
                return makeIcon(.mark)
            }
            img.isTemplate = true
            return img
        }
    }
}
