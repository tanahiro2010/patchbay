import AppKit
import PatchbayCore
import PatchbayHardware

@MainActor
private func renderViewToPNG(_ view: NSView, url: URL) -> Bool {
    view.layoutSubtreeIfNeeded()
    let size = view.bounds.size
    let scale = 2
    let pw = Int(size.width) * scale
    let ph = Int(size.height) * scale
    guard pw > 0, ph > 0,
          let rep = NSBitmapImageRep(
              bitmapDataPlanes: nil,
              pixelsWide: pw,
              pixelsHigh: ph,
              bitsPerSample: 8,
              samplesPerPixel: 4,
              hasAlpha: true,
              isPlanar: false,
              colorSpaceName: .deviceRGB,
              bytesPerRow: 0,
              bitsPerPixel: 0
          ) else {
        return false
    }
    rep.size = size
    NSGraphicsContext.saveGraphicsState()
    if let ctx = NSGraphicsContext(bitmapImageRep: rep) {
        NSGraphicsContext.current = ctx
        view.displayIgnoringOpacity(view.bounds, in: ctx)
    }
    NSGraphicsContext.restoreGraphicsState()
    guard let data = rep.representation(using: .png, properties: [:]) else { return false }
    do {
        try data.write(to: url)
        return true
    } catch {
        return false
    }
}

@MainActor
private func renderScreenshots(directory: String) -> Int32 {
    let dirURL = URL(fileURLWithPath: directory, isDirectory: true)
    try? FileManager.default.createDirectory(at: dirURL, withIntermediateDirectories: true)
    var ok = true
    for dark in [true, false] {
        let tone = dark ? "dark" : "light"
        let scenes: [(String, PickerModel)] = [
            ("overview", .previewOverview(dark: dark)),
            ("picker", .preview(dark: dark)),
            ("displays", .previewDisplays(dark: dark)),
            ("settings", .previewSettings(dark: dark)),
            ("shortcuts", .previewShortcuts(dark: dark)),
            ("states", .previewStates(dark: dark))
        ]
        for (name, model) in scenes {
            autoreleasepool {
                let view = PickerContentView(headless: true)
                view.render(model)
                ok = renderViewToPNG(view, url: dirURL.appendingPathComponent("\(name)-\(tone).png")) && ok
            }
        }
        autoreleasepool {
            let hud = ActivityHUDView(headless: true)
            hud.render(.preview(), appearance: Appearance(dark: dark))
            ok = renderViewToPNG(hud, url: dirURL.appendingPathComponent("activity-\(tone).png")) && ok
        }
    }
    return ok ? 0 : 1
}

@MainActor
private func runBench(iterations: Int) -> Int32 {
    let model = PickerModel.previewOverview(dark: true)
    let view = PickerContentView(headless: true)
    for _ in 0..<4 {
        autoreleasepool { view.render(model) }
    }
    let t0 = DispatchTime.now().uptimeNanoseconds
    for _ in 0..<iterations {
        autoreleasepool { view.render(model) }
    }
    let dt = Double(DispatchTime.now().uptimeNanoseconds - t0) / Double(iterations) / 1_000_000.0
    print(String(format: "appkit_render_avg_ms=%.3f iters=%d", dt, iterations))
    return 0
}

@MainActor
private final class PreviewGlassController: NSObject, NSWindowDelegate {
    private var model: PickerModel
    private let panel: PickerPanel
    private let pickerView: PickerContentView

    init(dark: Bool) {
        self.model = PickerModel.previewOverview(dark: dark)
        self.pickerView = PickerContentView(headless: false)
        self.panel = PickerPanel(
            contentRect: NSRect(x: 0, y: 0, width: PickerModel.panelWidth, height: 420),
            styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered,
            defer: false
        )
        super.init()
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = true
        panel.level = .popUpMenu
        panel.hidesOnDeactivate = false
        panel.isMovableByWindowBackground = true
        panel.contentView = pickerView
        panel.delegate = self

        pickerView.onMsg = { [weak self] msg in
            guard let self else { return }
            self.model.update(msg)
            let actions = self.model.takeActions()
            if actions.contains(.dismissWindow) {
                NSApp.terminate(nil)
                return
            }
            self.render()
        }
        render()
        if let screen = NSScreen.main ?? NSScreen.screens.first {
            let v = screen.visibleFrame
            let h = pickerView.contentHeight
            let x = floor(v.midX - PickerModel.panelWidth * 0.5)
            let y = floor(v.midY - h * 0.5)
            panel.setFrame(NSRect(x: x, y: y, width: PickerModel.panelWidth, height: h), display: true)
        }
        panel.makeKeyAndOrderFront(nil)
        panel.makeFirstResponder(pickerView)
        panel.invalidateShadow()
    }

    private func render() {
        pickerView.render(model)
        let h = pickerView.contentHeight
        var frame = panel.frame
        let oldTop = frame.maxY
        frame.size = NSSize(width: PickerModel.panelWidth, height: h)
        if oldTop > 0 { frame.origin.y = oldTop - h }
        panel.setFrame(frame, display: true)
        panel.invalidateShadow()
    }

    func describeHierarchy() -> String {
        panel.layoutIfNeeded()
        var lines: [String] = []
        func walk(_ view: NSView, depth: Int) {
            let pad = String(repeating: "  ", count: depth)
            lines.append("\(pad)\(type(of: view)) frame=\(view.frame)")
            for sub in view.subviews {
                walk(sub, depth: depth + 1)
            }
        }
        walk(pickerView, depth: 0)
        return lines.prefix(12).joined(separator: "\n")
    }

    func windowDidResignKey(_ notification: Notification) {
        NSApp.terminate(nil)
    }
}

@MainActor
private enum AppHolder {
    static var controller: AppController?
    static var previewController: PreviewGlassController?
}

@MainActor
private func startMain() {
    let args = Array(CommandLine.arguments.dropFirst())
    let app = NSApplication.shared
    app.setActivationPolicy(.accessory)

    if args.count >= 2 && args[0] == "--render" {
        exit(renderScreenshots(directory: args[1]))
    }
    if args.contains("--preview-glass") {
        let dark = args.contains("--light") ? false : (args.contains("--dark") ? true : SystemBackendMac().appearance().dark)
        let preview = PreviewGlassController(dark: dark)
        AppHolder.previewController = preview
        if args.contains("--probe") {
            RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.25))
            print(preview.describeHierarchy())
            exit(0)
        }
        app.activate(ignoringOtherApps: true)
        app.run()
        exit(0)
    }
    if args.contains("--bench") {
        exit(runBench(iterations: 100))
    }

    let role = SingleInstance.acquire {
        DispatchQueue.main.async {
            AppHolder.controller?.openPicker(click: nil)
        }
    }
    if case .forwarded = role {
        exit(0)
    }

    let controller = AppController()
    AppHolder.controller = controller
    if args.contains("--open") {
        controller.openPicker(click: nil)
    }
    app.run()
}

startMain()
