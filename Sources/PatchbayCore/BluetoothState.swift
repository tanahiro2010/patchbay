import Foundation

public enum BtAction: Equatable, Hashable, Sendable {
    case connect(Direction)
    case disconnect
}

public struct BtRequest: Equatable, Hashable, Sendable {
    public var id: UInt64
    public var action: BtAction

    public init(id: UInt64, action: BtAction) {
        self.id = id
        self.action = action
    }

    public var timeoutMessage: String {
        switch action {
        case .connect(let direction):
            "macOS did not expose the Bluetooth \(direction.label) route"
        case .disconnect:
            "macOS still reports a Bluetooth audio route"
        }
    }
}

public enum BtStatus: Equatable, Sendable {
    case idle
    case pending(BtAction)
    case failed(BtAction, String)
}

private struct BtOperation: Sendable {
    var request: BtRequest
    var error: String?
}

public struct BtConnections: Sendable {
    private var nextID: UInt64 = 0
    private var operations: [String: BtOperation] = [:]

    public init() {}

    public mutating func start(address: String, action: BtAction) -> BtRequest? {
        if let existing = operations[address], existing.error == nil {
            return nil
        }
        nextID += 1
        let request = BtRequest(id: nextID, action: action)
        operations[address] = BtOperation(request: request, error: nil)
        return request
    }

    @discardableResult
    public mutating func fail(address: String, request: BtRequest, error: String) -> Bool {
        guard var op = operations[address], op.request == request, op.error == nil else {
            return false
        }
        op.error = error
        operations[address] = op
        return true
    }

    @discardableResult
    public mutating func observe(_ devices: [Device]) -> Bool {
        let before = operations.count
        operations = operations.filter { address, op in
            func attached(_ direction: Direction?) -> Bool {
                devices.contains { device in
                    device.available
                        && (direction == nil || device.direction == direction)
                        && addressFromAudioUID(device.uid) == address
                }
            }
            switch op.request.action {
            case .connect(let dir): return !attached(dir)
            case .disconnect: return attached(nil)
            }
        }
        return operations.count != before
    }

    public func status(for device: Device) -> BtStatus {
        guard let address = addressFromAudioUID(device.uid), let op = operations[address] else {
            return .idle
        }
        guard let error = op.error else {
            return .pending(op.request.action)
        }
        switch op.request.action {
        case .connect where !device.available:
            return .failed(op.request.action, error)
        case .disconnect where device.available:
            return .failed(op.request.action, error)
        default:
            return .idle
        }
    }

    public mutating func clearFailures() {
        operations = operations.filter { $0.value.error == nil }
    }
}
