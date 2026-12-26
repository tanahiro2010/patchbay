import Foundation

public protocol AudioBackend: Sendable {
    func devices() throws -> [Device]
    func defaultDeviceID(_ direction: Direction) -> UInt32?
    func selectDefault(_ device: Device) throws
    func nativeControls(for device: Device) -> Controls
    func setVolume(for device: Device, value: Float) throws
    func setMuted(for device: Device, muted: Bool) throws
    func activeRoutes(input: Bool, output: Bool) throws -> [ActiveRoute]
    func stepAirPods(enabled: Bool) -> (UInt32, String)?
}

public protocol BluetoothBackend: Sendable {
    func pairedDevices() -> [BluetoothDevice]
    func connect(address: String) throws
    func disconnect(address: String) throws
}

public protocol DisplayBackend: Sendable {
    func displays() -> [Display]
    func screens() -> [Screen]
    func screenModes(id: UInt32) -> ModeList
    func setScreenMode(id: UInt32, uuid: String, resolution: Resolution) throws -> ModeTarget
    func brightness(for display: Display) -> Float?
    func setBrightness(for display: Display, value: Float) throws
    func ddcControls(audioName: String) -> Controls
    func ddcSetVolume(audioName: String, value: Float) throws
    func ddcSetMuted(audioName: String, muted: Bool) throws
    func lidIsClosed() -> Bool
}

public protocol SystemBackend: Sendable {
    func loginItemStatus() -> LoginItemStatus
    func setLoginItem(enabled: Bool) throws
    func openLoginItemsSettings()
    func appearance() -> Appearance
    func versionLabel() -> String
}

public func fixtureDevices() -> [Device] {
    [
        Device(
            id: 1,
            uid: "AirPods Pro",
            name: "AirPods Pro",
            direction: .output,
            active: true,
            available: true,
            canBeDefault: true,
            bluetooth: true,
            builtIn: false,
            supportsStereoHFP: true
        ),
        Device(
            id: 2,
            uid: "MacBook Pro Speakers",
            name: "MacBook Pro Speakers",
            direction: .output,
            active: false,
            available: true,
            canBeDefault: true,
            bluetooth: false,
            builtIn: true,
            supportsStereoHFP: false
        ),
        Device(
            id: 3,
            uid: "Studio Display",
            name: "Studio Display",
            direction: .output,
            active: false,
            available: true,
            canBeDefault: true,
            bluetooth: false,
            builtIn: false,
            supportsStereoHFP: false
        ),
        Device(
            id: 4,
            uid: "MacBook Pro Microphone",
            name: "MacBook Pro Microphone",
            direction: .input,
            active: true,
            available: true,
            canBeDefault: true,
            bluetooth: false,
            builtIn: true,
            supportsStereoHFP: false
        ),
        Device(
            id: 5,
            uid: "USB Audio Interface",
            name: "USB Audio Interface",
            direction: .input,
            active: false,
            available: true,
            canBeDefault: true,
            bluetooth: false,
            builtIn: false,
            supportsStereoHFP: false
        )
    ]
}

public final class FixtureBackend: AudioBackend, BluetoothBackend, DisplayBackend, SystemBackend, @unchecked Sendable {
    public var mockDevices: [Device] = fixtureDevices()
    public var mockPaired: [BluetoothDevice] = []
    public var mockLidClosed = false
    public var mockDark = true
    public var mockLoginStatus: LoginItemStatus = .notRegistered

    public init() {}

    public func devices() throws -> [Device] { mockDevices }
    public func defaultDeviceID(_ direction: Direction) -> UInt32? {
        mockDevices.first { $0.direction == direction && $0.active }?.id
    }
    public func selectDefault(_ device: Device) throws {
        for i in mockDevices.indices where mockDevices[i].direction == device.direction {
            mockDevices[i].active = mockDevices[i].id == device.id
        }
    }
    public func nativeControls(for device: Device) -> Controls {
        Controls(volume: .known(0.65), muted: .known(false))
    }
    public func setVolume(for device: Device, value: Float) throws {}
    public func setMuted(for device: Device, muted: Bool) throws {}
    public func activeRoutes(input: Bool, output: Bool) throws -> [ActiveRoute] { [] }
    public func stepAirPods(enabled: Bool) -> (UInt32, String)? { nil }
    public func pairedDevices() -> [BluetoothDevice] { mockPaired }
    public func connect(address: String) throws {}
    public func disconnect(address: String) throws {}
    public func displays() -> [Display] {
        [
            Display(uuid: "studio", name: "Editing Monitor"),
            Display(uuid: "desk", name: "Desk Monitor")
        ]
    }
    public func screens() -> [Screen] {
        [
            Screen(id: 1001, uuid: "studio", name: "Editing Monitor", builtin: false),
            Screen(id: 1002, uuid: "desk", name: "Desk Monitor", builtin: false)
        ]
    }
    public func screenModes(id: UInt32) -> ModeList {
        id == 1001 ? fixtureUltrawideModes() : fixtureDeskModes()
    }
    public func setScreenMode(id: UInt32, uuid: String, resolution: Resolution) throws -> ModeTarget {
        ModeTarget(resolution: resolution, refreshMHz: 120_000, id: 1)
    }
    public func brightness(for display: Display) -> Float? {
        display.uuid == "studio" ? 0.64 : 0.31
    }
    public func setBrightness(for display: Display, value: Float) throws {}
    public func ddcControls(audioName: String) -> Controls { Controls() }
    public func ddcSetVolume(audioName: String, value: Float) throws {}
    public func ddcSetMuted(audioName: String, muted: Bool) throws {}
    public func lidIsClosed() -> Bool { mockLidClosed }
    public func loginItemStatus() -> LoginItemStatus { mockLoginStatus }
    public func setLoginItem(enabled: Bool) throws {
        mockLoginStatus = enabled ? .enabled : .notRegistered
    }
    public func openLoginItemsSettings() {}
    public func appearance() -> Appearance { Appearance(dark: mockDark) }
    public func versionLabel() -> String { "Version 1.0.0" }
}
