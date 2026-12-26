import AppKit
import Darwin
import Foundation
import PatchbayCore
import ServiceManagement

public final class SystemBackendMac: SystemBackend, @unchecked Sendable {
    public init() {}

    public func loginItemStatus() -> LoginItemStatus {
        switch SMAppService.mainApp.status {
        case .enabled: .enabled
        case .requiresApproval: .requiresApproval
        default: .notRegistered
        }
    }

    public func setLoginItem(enabled: Bool) throws {
        do {
            if enabled {
                try SMAppService.mainApp.register()
            } else {
                try SMAppService.mainApp.unregister()
            }
        } catch {
            throw "Could not \(enabled ? "enable" : "disable") Open at login: \(error.localizedDescription)"
        }
    }

    public func openLoginItemsSettings() {
        SMAppService.openSystemSettingsLoginItems()
    }

    public func appearance() -> Appearance {
        let style = UserDefaults.standard.string(forKey: "AppleInterfaceStyle")
        let dark = style?.caseInsensitiveCompare("Dark") == .orderedSame
        let ws = NSWorkspace.shared
        return Appearance(
            dark: dark,
            reducedTransparency: ws.accessibilityDisplayShouldReduceTransparency,
            reducedMotion: ws.accessibilityDisplayShouldReduceMotion,
            increasedContrast: ws.accessibilityDisplayShouldIncreaseContrast,
            doubleClickInterval: NSEvent.doubleClickInterval
        )
    }

    public func versionLabel() -> String {
        let short = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String
        return formatVersionLabel(short)
    }

    public static func settingsDirectory() -> URL? {
        guard let home = FileManager.default.homeDirectoryForCurrentUser.path.isEmpty
            ? nil
            : FileManager.default.homeDirectoryForCurrentUser else {
            return nil
        }
        let support = home.appendingPathComponent("Library/Application Support", isDirectory: true)
        let current = support.appendingPathComponent("Patchbay", isDirectory: true)
        let legacy = support.appendingPathComponent("Audio Switcher", isDirectory: true)
        migrateLegacy(from: legacy, to: current)
        return current
    }

    private static func migrateLegacy(from legacy: URL, to current: URL) {
        let fm = FileManager.default
        let marker = current.appendingPathComponent(".settings-migration")
        guard !fm.fileExists(atPath: marker.path), fm.fileExists(atPath: legacy.path) else { return }
        try? fm.createDirectory(at: current, withIntermediateDirectories: true)
        for name in ["priorities.json", "ddc-audio.json"] {
            let src = legacy.appendingPathComponent(name)
            let dst = current.appendingPathComponent(name)
            if fm.fileExists(atPath: src.path), !fm.fileExists(atPath: dst.path) {
                try? fm.copyItem(at: src, to: dst)
            }
        }
        try? fm.createDirectory(at: marker, withIntermediateDirectories: true)
    }
}

public enum SingleInstance {
    public enum Role {
        case primary(Int32)
        case forwarded
    }

    public static func acquire(onReopen: @escaping @Sendable () -> Void) -> Role {
        let dir = URL(fileURLWithPath: NSTemporaryDirectory(), isDirectory: true)
            .appendingPathComponent(PatchbayConstants.bundleID, isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let sockPath = dir.appendingPathComponent("instance.sock").path
        var addr = sockaddr_un()
        addr.sun_family = sa_family_t(AF_UNIX)
        withUnsafeMutableBytes(of: &addr.sun_path) { raw in
            let utf8 = Array(sockPath.utf8)
            for i in 0..<min(utf8.count, raw.count - 1) {
                raw[i] = utf8[i]
            }
        }
        let probe = socket(AF_UNIX, SOCK_STREAM, 0)
        if probe >= 0 {
            let ok = withUnsafePointer(to: &addr) { ptr in
                ptr.withMemoryRebound(to: sockaddr.self, capacity: 1) { sa in
                    Darwin.connect(probe, sa, socklen_t(MemoryLayout<sockaddr_un>.size)) == 0
                }
            }
            if ok {
                var byte: UInt8 = 1
                _ = write(probe, &byte, 1)
                close(probe)
                return .forwarded
            }
            close(probe)
        }
        unlink(sockPath)
        let srv = socket(AF_UNIX, SOCK_STREAM, 0)
        guard srv >= 0 else { return .primary(-1) }
        let bound = withUnsafePointer(to: &addr) { ptr in
            ptr.withMemoryRebound(to: sockaddr.self, capacity: 1) { sa in
                bind(srv, sa, socklen_t(MemoryLayout<sockaddr_un>.size)) == 0
            }
        }
        guard bound, listen(srv, 4) == 0 else {
            close(srv)
            return .primary(-1)
        }
        DispatchQueue.global(qos: .utility).async {
            while true {
                let client = accept(srv, nil, nil)
                if client < 0 {
                    if errno == EINTR { continue }
                    break
                }
                var b: UInt8 = 0
                _ = read(client, &b, 1)
                close(client)
                onReopen()
            }
        }
        return .primary(srv)
    }
}
