import Foundation

public enum SimulatorStatus: String, Codable, Sendable {
    case ok
    case unsupported
    case unavailable
    case error
}

public struct SimulatorDevice: Codable, Sendable, Equatable, Identifiable {
    public let name: String
    public let udid: String
    public let runtime: String
    public let state: String
    public let availabilityError: String?
    public let path: String
    public let bytes: UInt64?

    public var id: String { udid }

    public init(
        name: String,
        udid: String,
        runtime: String,
        state: String,
        availabilityError: String?,
        path: String,
        bytes: UInt64?
    ) {
        self.name = name
        self.udid = udid
        self.runtime = runtime
        self.state = state
        self.availabilityError = availabilityError
        self.path = path
        self.bytes = bytes
    }
}

public enum SimulatorOutcomeStatus: String, Codable, Sendable {
    case deleted
    case stillPresent = "still-present"
    case failed
}

public struct SimulatorDeviceOutcome: Codable, Sendable, Equatable, Identifiable {
    public let udid: String
    public let name: String
    public let runtime: String
    public let status: SimulatorOutcomeStatus
    public let bytes: UInt64?
    public let detail: String?

    public var id: String { udid }

    public init(
        udid: String,
        name: String,
        runtime: String,
        status: SimulatorOutcomeStatus,
        bytes: UInt64?,
        detail: String?
    ) {
        self.udid = udid
        self.name = name
        self.runtime = runtime
        self.status = status
        self.bytes = bytes
        self.detail = detail
    }
}

public enum SimulatorDeletionStatus: String, Codable, Sendable {
    case ran
    case nothing = "none"
    case refused
    case failed
}

public struct SimulatorDeletion: Codable, Sendable, Equatable {
    public let status: SimulatorDeletionStatus
    public let reason: String?
    public let detail: String
    public let outcomes: [SimulatorDeviceOutcome]
    public let freedBytes: UInt64

    public init(
        status: SimulatorDeletionStatus,
        reason: String?,
        detail: String,
        outcomes: [SimulatorDeviceOutcome],
        freedBytes: UInt64
    ) {
        self.status = status
        self.reason = reason
        self.detail = detail
        self.outcomes = outcomes
        self.freedBytes = freedBytes
    }

    public func count(_ status: SimulatorOutcomeStatus) -> Int {
        outcomes.filter { $0.status == status }.count
    }
}

public struct SimulatorReport: Codable, Sendable, Equatable {
    public let platform: String
    public let status: SimulatorStatus
    public let message: String?
    public let devices: [SimulatorDevice]
    public let totalBytes: UInt64
    public let deletion: SimulatorDeletion?

    public init(
        platform: String,
        status: SimulatorStatus,
        message: String?,
        devices: [SimulatorDevice],
        totalBytes: UInt64,
        deletion: SimulatorDeletion?
    ) {
        self.platform = platform
        self.status = status
        self.message = message
        self.devices = devices
        self.totalBytes = totalBytes
        self.deletion = deletion
    }

    public var hasUnmeasuredDevice: Bool {
        devices.contains { $0.bytes == nil }
    }
}

public enum SimulatorRuntime {
    private static let prefix = "com.apple.CoreSimulator.SimRuntime."

    public static func label(_ identifier: String) -> String {
        guard identifier.hasPrefix(prefix) else { return identifier }
        let tail = String(identifier.dropFirst(prefix.count))
        let parts = tail.split(separator: "-").map(String.init)
        guard parts.count >= 2, parts.dropFirst().allSatisfy({ Int($0) != nil }) else { return tail }
        let platform = parts[0] == "xrOS" ? "visionOS" : parts[0]
        return "\(platform) \(parts.dropFirst().joined(separator: "."))"
    }
}
