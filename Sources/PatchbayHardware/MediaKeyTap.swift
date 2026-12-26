import AppKit
import ApplicationServices
import CoreGraphics
import Foundation
import PatchbayCore

public final class MediaKeyController: @unchecked Sendable {
    private let lock = NSLock()
    private var gate: MediaKeyGate?
    private var latch = MediaKeyLatch()
    private var reconfiguring = false
    private var tapPort: CFMachPort?
    private var runLoop: CFRunLoop?
    private var tapThread: Thread?
    private var onAction: (@Sendable (MediaKeyAction) -> Void)?
    private var onAccessChange: (@Sendable (KeyAccess) -> Void)?

    public init() {}

    public var isTrusted: Bool {
        AXIsProcessTrusted()
    }

    public func setCallbacks(
        onAction: @escaping @Sendable (MediaKeyAction) -> Void,
        onAccessChange: @escaping @Sendable (KeyAccess) -> Void
    ) {
        lock.lock()
        self.onAction = onAction
        self.onAccessChange = onAccessChange
        lock.unlock()
    }

    public func updateGate(_ gate: MediaKeyGate?) {
        lock.lock()
        self.gate = gate
        lock.unlock()
    }

    public func setReconfiguring(_ reconfiguring: Bool) {
        lock.lock()
        self.reconfiguring = reconfiguring
        lock.unlock()
    }

    public func setWanted(_ wanted: Bool, prompt: Bool) -> KeyAccess {
        if !wanted {
            stop()
            return .off
        }
        if !AXIsProcessTrusted() {
            if prompt {
                let opts = ["AXTrustedCheckOptionPrompt": true] as CFDictionary
                AXIsProcessTrustedWithOptions(opts)
            }
            return .needed
        }
        if tapThread == nil {
            return start() ? .active : .failed(mediaKeyTapError)
        }
        return .active
    }

    public func allowInSystemSettings() -> KeyAccess {
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility") {
            NSWorkspace.shared.open(url)
        }
        return AXIsProcessTrusted() ? .active : .needed
    }

    public func status(wanted: Bool) -> KeyAccess {
        guard wanted else { return .off }
        if !AXIsProcessTrusted() { return .needed }
        return tapPort != nil ? .active : .needed
    }

    private func start() -> Bool {
        let sem = DispatchSemaphore(value: 0)
        let thread = Thread { [weak self] in
            guard let self else { sem.signal(); return }
            let rl = CFRunLoopGetCurrent()
            let mask = CGEventMask(1 << NSEvent.EventType.systemDefined.rawValue)
            let userInfo = Unmanaged.passUnretained(self).toOpaque()
            guard let port = CGEvent.tapCreate(
                tap: .cgSessionEventTap,
                place: .headInsertEventTap,
                options: .defaultTap,
                eventsOfInterest: mask,
                callback: { _, type, event, info in
                    guard let info else { return Unmanaged.passUnretained(event) }
                    let ctrl = Unmanaged<MediaKeyController>.fromOpaque(info).takeUnretainedValue()
                    return ctrl.handleEvent(type: type, event: event)
                },
                userInfo: userInfo
            ) else {
                sem.signal()
                return
            }
            let src = CFMachPortCreateRunLoopSource(nil, port, 0)
            self.lock.lock()
            self.tapPort = port
            self.runLoop = rl
            self.lock.unlock()
            CFRunLoopAddSource(rl, src, .commonModes)
            sem.signal()
            CFRunLoopRun()
            CFRunLoopSourceInvalidate(src)
            CFMachPortInvalidate(port)
            self.lock.lock()
            self.tapPort = nil
            self.runLoop = nil
            self.lock.unlock()
        }
        thread.name = "patchbay-media-keys"
        thread.start()
        sem.wait()
        lock.lock()
        let started = tapPort != nil
        if started {
            tapThread = thread
        }
        lock.unlock()
        return started
    }

    public func stop() {
        lock.lock()
        let port = tapPort
        let rl = runLoop
        tapThread = nil
        lock.unlock()
        if let port { CGEvent.tapEnable(tap: port, enable: false) }
        if let rl { CFRunLoopStop(rl) }
    }

    private func handleEvent(type: CGEventType, event: CGEvent) -> Unmanaged<CGEvent>? {
        if type == .tapDisabledByTimeout {
            lock.lock()
            let port = tapPort
            lock.unlock()
            if let port { CGEvent.tapEnable(tap: port, enable: true) }
            return Unmanaged.passUnretained(event)
        }
        guard type.rawValue == UInt32(NSEvent.EventType.systemDefined.rawValue),
              let nsEvent = NSEvent(cgEvent: event),
              let (key, phase) = decodeMediaKey(subtype: nsEvent.subtype.rawValue, data1: nsEvent.data1) else {
            return Unmanaged.passUnretained(event)
        }
        var step: KeyStep?
        var cursorDisplay: UInt32?
        if phase == .down {
            step = mediaKeyModifiers(event.flags.rawValue)
            if step != nil && key.isBrightness {
                var displays = [CGDirectDisplayID](repeating: 0, count: 2)
                var count: UInt32 = 0
                if CGGetDisplaysWithPoint(event.location, 2, &displays, &count) == .success {
                    if count == 1 { cursorDisplay = displays[0] }
                    else if count > 1 { step = nil }
                } else {
                    step = nil
                }
            }
        }
        lock.lock()
        let verdict = latch.decide(
            key: key,
            phase: phase,
            step: step,
            cursorDisplay: cursorDisplay,
            gate: gate,
            reconfiguring: reconfiguring
        )
        let callback = onAction
        lock.unlock()
        switch verdict {
        case .pass:
            return Unmanaged.passUnretained(event)
        case .swallow:
            return nil
        case .act(let action):
            callback?(action)
            return nil
        }
    }
}
