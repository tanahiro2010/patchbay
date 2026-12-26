import Foundation
import IOBluetooth
import PatchbayCore

public final class IOBluetoothBackend: BluetoothBackend, @unchecked Sendable {
    public init() {}

    public func pairedDevices() -> [BluetoothDevice] {
        guard let raw = IOBluetoothDevice.pairedDevices() as? [IOBluetoothDevice] else { return [] }
        return raw.compactMap { dev in
            guard let addrRaw = dev.addressString, let address = canonicalAddress(addrRaw) else { return nil }
            let rawName = dev.nameOrAddress ?? address
            let name = canonicalAddress(rawName) == address ? address : rawName
            let (hasOut, hasIn) = capabilities(dev)
            return BluetoothDevice(
                name: name,
                address: address,
                connected: dev.isConnected(),
                hasOutput: hasOut,
                hasInput: hasIn
            )
        }
    }

    public func connect(address: String) throws {
        guard let dev = findPaired(address) else { throw "The Bluetooth device is no longer paired" }
        let status = dev.openConnection()
        if status != kIOReturnSuccess && !dev.isConnected() {
            throw String(format: "Could not reconnect (IOBluetooth status 0x%08x)", UInt32(bitPattern: status))
        }
    }

    public func disconnect(address: String) throws {
        guard let dev = findPaired(address) else { throw "The Bluetooth device is no longer paired" }
        guard dev.isConnected() else { return }
        let status = dev.closeConnection()
        if status != kIOReturnSuccess && dev.isConnected() {
            throw String(format: "Could not disconnect (IOBluetooth status 0x%08x)", UInt32(bitPattern: status))
        }
    }

    private func findPaired(_ address: String) -> IOBluetoothDevice? {
        guard let raw = IOBluetoothDevice.pairedDevices() as? [IOBluetoothDevice] else { return nil }
        return raw.first { dev in
            dev.addressString.flatMap(canonicalAddress) == address
        }
    }

    private func capabilities(_ dev: IOBluetoothDevice) -> (Bool, Bool) {
        let cls = dev.classOfDevice
        let major = (cls & 0x0000_1F00) >> 8
        let minor = (cls & 0x0000_00FC) >> 2
        let service = (cls & 0x00FF_E000) >> 13
        let isAudio = major == 0x04
        var hasHFP = false
        var hasA2DP = false
        if let records = dev.services as? [IOBluetoothSDPServiceRecord] {
            for rec in records {
                if rec.matchesUUID16(0x1108) || rec.matchesUUID16(0x111E) { hasHFP = true }
                if rec.matchesUUID16(0x110B) { hasA2DP = true }
            }
        }
        let hasInput = (isAudio && (minor == 1 || minor == 2 || minor == 4 || (service & 0x040) != 0)) || hasHFP
        let hasOutput = (isAudio && (minor == 1 || minor == 2 || (5...11).contains(minor) || minor == 15 || (service & 0x020) != 0))
            || hasHFP || hasA2DP
        return (hasOutput, hasInput)
    }
}
