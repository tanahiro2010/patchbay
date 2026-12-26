import Foundation

public struct DisplayLevel: Equatable, Sendable {
    public var display: Display
    public var level: Float
    public var previewing: Bool
    public var inFlight: Bool
    public var requested: Float?

    public init(
        display: Display,
        level: Float,
        previewing: Bool = false,
        inFlight: Bool = false,
        requested: Float? = nil
    ) {
        self.display = display
        self.level = level
        self.previewing = previewing
        self.inFlight = inFlight
        self.requested = requested
    }
}

public struct ScreenEntry: Equatable, Sendable {
    public var screen: Screen
    public var modes: ModeList
    public var pending: Resolution?

    public init(screen: Screen, modes: ModeList, pending: Resolution? = nil) {
        self.screen = screen
        self.modes = modes
        self.pending = pending
    }
}

public enum DisplayWrite: Equatable, Sendable {
    case brightness(Display, Float)
    case mode(id: UInt32, uuid: String, name: String, resolution: Resolution)
}

public enum DisplayEffect: Equatable, Sendable {
    case start(UInt64)
    case stop
    case write(DisplayWrite)
}

public struct DisplayPanel: Sendable {
    public var ready = false
    public var levels: [DisplayLevel] = []
    public var screens: [ScreenEntry] = []
    public var issue: String?
    public var applying = false
    public var selected: String?
    public var session: UInt64 = 0
    public var enabled = false
    public var active = false
    private var effects: [DisplayEffect] = []

    public init() {}

    public static func live() -> DisplayPanel {
        var panel = DisplayPanel()
        panel.enabled = true
        return panel
    }

    public static func fixture() -> DisplayPanel {
        var panel = DisplayPanel()
        panel.ready = true
        panel.levels = [
            DisplayLevel(display: Display(uuid: "studio", name: "Editing Monitor"), level: 0.64),
            DisplayLevel(display: Display(uuid: "desk", name: "Desk Monitor"), level: 0.31)
        ]
        panel.screens = [
            ScreenEntry(screen: Screen(id: 1001, uuid: "studio", name: "Editing Monitor", builtin: false), modes: fixtureUltrawideModes()),
            ScreenEntry(screen: Screen(id: 1002, uuid: "desk", name: "Desk Monitor", builtin: false), modes: fixtureDeskModes())
        ]
        return panel
    }

    public mutating func takeEffects() -> [DisplayEffect] {
        let taken = effects
        effects.removeAll()
        return taken
    }

    public mutating func start() {
        guard enabled, !active else { return }
        issue = nil
        ready = false
        session += 1
        active = true
        effects.append(.start(session))
    }

    public mutating func stop() {
        session += 1
        let wasActive = active
        active = false
        applying = false
        for i in screens.indices { screens[i].pending = nil }
        for i in levels.indices {
            if let requested = levels[i].requested {
                levels[i].requested = nil
                if wasActive {
                    effects.append(.write(.brightness(levels[i].display, requested)))
                }
            }
            levels[i].previewing = false
            levels[i].inFlight = false
        }
        if wasActive {
            effects.append(.stop)
        }
    }

    @discardableResult
    public mutating func refreshed(
        session: UInt64,
        levels incomingLevels: [(Display, Float)],
        screens incomingScreens: [(Screen, ModeList)]
    ) -> Bool {
        guard self.session == session else { return false }
        let c1 = refreshLevels(incomingLevels)
        let c2 = refreshScreens(incomingScreens)
        return c1 || c2
    }

    private mutating func refreshLevels(_ incoming: [(Display, Float)]) -> Bool {
        var changed = !ready || incoming.count != levels.count
        ready = true
        var next: [DisplayLevel] = []
        next.reserveCapacity(incoming.count)
        for (idx, (display, rawLevel)) in incoming.enumerated() {
            let old = levels.first { $0.display.uuid == display.uuid }
            let previewing = old?.previewing ?? false
            let inFlight = old?.inFlight ?? false
            let requested = old?.requested
            let effectiveLevel = (inFlight || previewing || requested != nil) ? (old?.level ?? rawLevel) : rawLevel
            if idx >= levels.count
                || levels[idx].display != display
                || levels[idx].level != effectiveLevel {
                changed = true
            }
            next.append(DisplayLevel(
                display: display,
                level: effectiveLevel,
                previewing: previewing,
                inFlight: inFlight,
                requested: requested
            ))
        }
        levels = next
        return changed
    }

    private mutating func refreshScreens(_ incoming: [(Screen, ModeList)]) -> Bool {
        let next = incoming.map { screen, modes in
            let pending = applying ? screens.first(where: { $0.screen.uuid == screen.uuid })?.pending : nil
            return ScreenEntry(screen: screen, modes: modes, pending: pending)
        }
        let changed = next != screens
        screens = next
        return changed
    }

    public mutating func brightnessWritten(session: UInt64, uuid: String, error: String?) {
        guard self.session == session else { return }
        if let idx = levels.firstIndex(where: { $0.display.uuid == uuid }) {
            levels[idx].inFlight = false
        }
        issue = error
        sendRequested(uuid: uuid)
    }

    public func screen(uuid: String) -> ScreenEntry? {
        screens.first { $0.screen.uuid == uuid }
    }

    public func levelFor(_ screen: Screen) -> DisplayLevel? {
        levels.first { screen.owns($0.display) }
    }

    public func level(uuid: String) -> Float? {
        levels.first { $0.display.uuid == uuid }?.level
    }

    @discardableResult
    public mutating func chooseResolution(uuid: String, resolution: Resolution) -> Bool {
        guard !applying, let idx = screens.firstIndex(where: { $0.screen.uuid == uuid }) else {
            return false
        }
        if screens[idx].modes.current?.resolution == resolution { return false }
        guard let target = screens[idx].modes.choices.first(where: { $0.target.resolution == resolution })?.target else {
            return false
        }
        issue = nil
        if active {
            let s = screens[idx].screen
            effects.append(.write(.mode(id: s.id, uuid: s.uuid, name: s.name, resolution: resolution)))
            screens[idx].pending = resolution
            applying = true
        } else {
            screens[idx].modes = screens[idx].modes.withCurrent(target)
        }
        return true
    }

    @discardableResult
    public mutating func resolutionApplied(
        session: UInt64,
        uuid: String,
        name: String,
        result: Result<ModeTarget, String>
    ) -> Bool {
        guard self.session == session else { return false }
        applying = false
        if let idx = screens.firstIndex(where: { $0.screen.uuid == uuid }) {
            screens[idx].pending = nil
            if case .success(let target) = result {
                screens[idx].modes = screens[idx].modes.withCurrent(target)
            }
        }
        switch result {
        case .success:
            return true
        case .failure(let error):
            issue = "\(name): \(error)"
            return false
        }
    }

    @discardableResult
    public mutating func keyApplied(uuid: String, level: Float) -> Bool {
        guard let idx = levels.firstIndex(where: { $0.display.uuid == uuid }) else { return false }
        let entry = levels[idx]
        guard !entry.previewing, !entry.inFlight, entry.requested == nil, entry.level != level else {
            return false
        }
        levels[idx].level = level
        return true
    }

    public mutating func select(uuid: String) {
        selected = uuid
    }

    public mutating func adjustSelected(delta: Float) {
        let target = selected.flatMap { sel in levels.first { $0.display.uuid == sel } } ?? levels.first
        if let target {
            set(uuid: target.display.uuid, level: target.level + delta)
        }
    }

    public mutating func preview(uuid: String, level: Float) {
        select(uuid: uuid)
        if let idx = levels.firstIndex(where: { $0.display.uuid == uuid }) {
            levels[idx].previewing = true
        }
        set(uuid: uuid, level: level)
    }

    public mutating func finishDrag(uuid: String, level: Float, original: Float, cancelled: Bool) {
        if let idx = levels.firstIndex(where: { $0.display.uuid == uuid }) {
            levels[idx].previewing = false
        }
        set(uuid: uuid, level: cancelled ? original : level)
    }

    public mutating func set(uuid: String, level raw: Float) {
        guard raw.isFinite else { return }
        let clamped = Swift.min(Swift.max(raw, 0), 1)
        guard let idx = levels.firstIndex(where: { $0.display.uuid == uuid }) else { return }
        guard levels[idx].level != clamped else { return }
        levels[idx].level = clamped
        levels[idx].requested = clamped
        sendRequested(uuid: uuid)
    }

    public mutating func writeFailed(_ write: DisplayWrite) {
        guard active else { return }
        switch write {
        case .brightness(let display, _):
            if let idx = levels.firstIndex(where: { $0.display.uuid == display.uuid }) {
                levels[idx].inFlight = false
            }
            issue = "Display controls are unavailable"
        case .mode(_, let uuid, let name, _):
            _ = resolutionApplied(session: session, uuid: uuid, name: name, result: .failure("Display controls are unavailable"))
        }
    }

    private mutating func sendRequested(uuid: String) {
        guard let idx = levels.firstIndex(where: { $0.display.uuid == uuid }),
              !levels[idx].inFlight,
              let level = levels[idx].requested else {
            return
        }
        levels[idx].requested = nil
        if active {
            levels[idx].inFlight = true
            effects.append(.write(.brightness(levels[idx].display, level)))
        }
    }
}

extension String: @retroactive Error {}
