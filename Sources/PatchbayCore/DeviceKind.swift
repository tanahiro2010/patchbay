import Foundation

public enum DeviceKind: Equatable, Hashable, Sendable {
    case builtIn
    case earbuds
    case headphones
    case virtual
    case display
    case phone
    case camera
    case other

    public static func of(_ device: Device) -> DeviceKind {
        let name = device.name.lowercased()
        func mentions(_ terms: [String]) -> Bool {
            terms.contains { name.contains($0) }
        }
        if device.builtIn { return .builtIn }
        if name.contains("airpods max") { return .headphones }
        if mentions(["airpods", "buds"]) { return .earbuds }
        if device.bluetooth || name.contains("beats") { return .headphones }
        if mentions(["blackhole", "virtual", "aggregate"]) { return .virtual }
        if mentions(["display", "hdmi", "dell", "monitor"]) { return .display }
        if mentions(["iphone", "iphn", "continuity"]) { return .phone }
        if mentions(["webcam", "camera", "c922"]) { return .camera }
        return .other
    }

    public func symbolName(direction: Direction) -> String {
        switch self {
        case .builtIn: "laptopcomputer"
        case .earbuds: "airpodspro"
        case .headphones: "headphones"
        case .virtual: "waveform"
        case .display: "display"
        case .phone: "iphone"
        case .camera: "web.camera"
        case .other: audioSymbolName(direction: direction, muted: false)
        }
    }
}

public func audioSymbolName(direction: Direction, muted: Bool) -> String {
    switch (direction, muted) {
    case (.input, false): "mic"
    case (.input, true): "mic.slash"
    case (.output, false): "speaker.wave.2"
    case (.output, true): "speaker.slash"
    }
}

public enum MenuBarIcon: String, Codable, Equatable, Hashable, Sendable {
    case output
    case fixed
}

public enum TrayGlyph: Equatable, Hashable, Sendable {
    case mark
    case kind(DeviceKind)
}

public func trayGlyph(mode: MenuBarIcon, output: Device?) -> TrayGlyph {
    if mode == .output, let output {
        return .kind(DeviceKind.of(output))
    }
    return .mark
}

public func trayLabel(output: Device?) -> String {
    if let output {
        return "\(PatchbayConstants.title) — \(output.name)"
    }
    return PatchbayConstants.title
}
