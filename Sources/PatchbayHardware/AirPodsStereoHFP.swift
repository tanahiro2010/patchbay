// Copyright (c) 2026 Kaeden Murphy (Adapted from Airband, MIT)
import CoreAudio
import Foundation
import PatchbayCore

final class AirPodsStereoHFP: @unchecked Sendable {
    private let lock = NSLock()
    private var leasedID: AudioObjectID = 0
    private var savedVolume: Float?
    private var highRateSince: Date?
    private var settled = false

    func step(enabled: Bool) -> (UInt32, String)? {
        lock.lock()
        defer { lock.unlock() }
        let defOut = getAudioProperty(
            AudioObjectID(kAudioObjectSystemObject),
            selector: kAudioHardwarePropertyDefaultOutputDevice,
            defaultValue: AudioObjectID(0)
        ) ?? 0
        if !enabled {
            if leasedID != 0 {
                let running = getAudioProperty(leasedID, selector: kAudioDevicePropertyDeviceIsRunningSomewhere, defaultValue: UInt32(0)) ?? 0
                if running == 0 {
                    _ = setBluetoothFormat(leasedID, format: 0)
                    leasedID = 0
                    settled = false
                    highRateSince = nil
                }
            }
            return nil
        }
        guard defOut != 0,
              (getAudioProperty(defOut, selector: kStereoHFPSupported, defaultValue: UInt32(0)) ?? 0) == 1 else {
            return nil
        }
        let allowed = getAudioProperty(defOut, selector: kStereoHFPAllowed, defaultValue: UInt32(0)) ?? 0
        let btAddr = AudioObjectPropertyAddress(mSelector: kBluetoothFormat, mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain)
        guard allowed == 1, isAudioPropertySettable(defOut, address: btAddr) else {
            return (defOut, AirPodsStatus.unavailable.label)
        }
        let profile = getAudioProperty(defOut, selector: kCurrentProfile, defaultValue: UInt32(0)) ?? 0
        let rate = getAudioProperty(defOut, selector: kAudioDevicePropertyNominalSampleRate, defaultValue: Double(0)) ?? 0
        if profile == kStereoHFPProfile {
            if abs(rate - 48_000.0) <= 0.5 {
                let started = highRateSince ?? Date()
                highRateSince = started
                if !settled && Date().timeIntervalSince(started) < 1.2 {
                    clampVolume(defOut)
                    return (defOut, AirPodsStatus.stabilizing.label)
                }
                if !settled, let saved = savedVolume {
                    restoreVolume(defOut, value: saved)
                }
                settled = true
                return (defOut, AirPodsStatus.active.label)
            }
            return (defOut, AirPodsStatus.stabilizing.label)
        }
        settled = false
        highRateSince = nil
        if leasedID != defOut {
            let running = getAudioProperty(defOut, selector: kAudioDevicePropertyDeviceIsRunningSomewhere, defaultValue: UInt32(0)) ?? 0
            if running != 0 {
                return (defOut, AirPodsStatus.waitingForPlaybackPause.label)
            }
            savedVolume = readVolume(defOut)
            if setBluetoothFormat(defOut, format: 1) {
                leasedID = defOut
            }
        }
        return (defOut, AirPodsStatus.armed.label)
    }

    private func readVolume(_ id: AudioObjectID) -> Float? {
        guard let addr = writableVolumeAddresses(id, scope: kAudioObjectPropertyScopeOutput).first else { return nil }
        return getAudioProperty(id, selector: addr.mSelector, scope: addr.mScope, element: addr.mElement, defaultValue: Float(0))
    }

    private func clampVolume(_ id: AudioObjectID) {
        for addr in writableVolumeAddresses(id, scope: kAudioObjectPropertyScopeOutput) {
            _ = setAudioProperty(id, address: addr, value: Float(0))
        }
    }

    private func restoreVolume(_ id: AudioObjectID, value: Float) {
        for addr in writableVolumeAddresses(id, scope: kAudioObjectPropertyScopeOutput) {
            _ = setAudioProperty(id, address: addr, value: value)
        }
    }

    private func setBluetoothFormat(_ id: AudioObjectID, format: Int32) -> Bool {
        let dict: CFDictionary = ["kBluetoothAudioDevicePropertyFormat": NSNumber(value: format)] as CFDictionary
        var ref: Unmanaged<CFDictionary>? = Unmanaged.passUnretained(dict)
        var addr = AudioObjectPropertyAddress(mSelector: kBluetoothFormat, mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain)
        return AudioObjectSetPropertyData(id, &addr, 0, nil, UInt32(MemoryLayout<Unmanaged<CFDictionary>?>.size), &ref) == noErr
    }
}
