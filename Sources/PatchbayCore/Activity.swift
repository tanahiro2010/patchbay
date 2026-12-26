import Foundation

public struct AlertFlags: OptionSet, Hashable, Sendable {
    public let rawValue: UInt8
    public init(rawValue: UInt8) { self.rawValue = rawValue }

    public static let micAlert = AlertFlags(rawValue: 1)
    public static let outputAlert = AlertFlags(rawValue: 2)
    public static let stereoHFP = AlertFlags(rawValue: 8)
}

public struct Activity: Equatable, Sendable {
    public var input: String
    public var output: String

    public init(input: String = "", output: String = "") {
        self.input = input
        self.output = output
    }
}

public struct ActivityPopup: Equatable, Sendable {
    public var activity: Activity
    public var panelOpacity: PanelOpacity
    public var sequence: UInt64

    public init(
        activity: Activity = Activity(),
        panelOpacity: PanelOpacity = PanelOpacity(),
        sequence: UInt64 = 0
    ) {
        self.activity = activity
        self.panelOpacity = panelOpacity
        self.sequence = sequence
    }

    public static func preview() -> ActivityPopup {
        ActivityPopup(activity: Activity(input: "USB Audio Interface"), sequence: 1)
    }
}

public func activityChange(previous: [ActiveRoute], current: [ActiveRoute]) -> Activity? {
    func hasNew(_ direction: Direction) -> Bool {
        current.contains { cur in
            cur.direction == direction
                && !previous.contains { old in old.id == cur.id && old.direction == direction }
        }
    }
    func label(_ direction: Direction) -> String {
        let matching = current.filter { $0.direction == direction }.map(\.name)
        let shown = matching.prefix(3).joined(separator: " · ")
        let remaining = matching.count - min(matching.count, 3)
        return remaining > 0 ? "\(shown) +\(remaining)" : shown
    }
    let inNew = hasNew(.input)
    let outNew = hasNew(.output)
    guard inNew || outNew else { return nil }
    return Activity(
        input: inNew ? label(.input) : "",
        output: outNew ? label(.output) : ""
    )
}
