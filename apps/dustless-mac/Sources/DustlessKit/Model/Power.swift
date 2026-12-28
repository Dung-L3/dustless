import Foundation

public enum PowerOutcomeStatus: String, Codable, Sendable {
    case ran
    case refused
    case failed
    case notApplicable = "not-applicable"
}

public struct PowerOutcome: Codable, Sendable, Equatable {
    public let status: PowerOutcomeStatus
    public let detail: String

    public init(status: PowerOutcomeStatus, detail: String) {
        self.status = status
        self.detail = detail
    }
}

public struct PowerReport: Codable, Sendable, Equatable {
    public let platform: String
    public let onBattery: Bool?
    public let lowPowerModeActive: Bool?
    public let lowPowerModeBattery: Bool?
    public let changed: Bool
    public let outcome: PowerOutcome?

    public init(
        platform: String,
        onBattery: Bool?,
        lowPowerModeActive: Bool?,
        lowPowerModeBattery: Bool?,
        changed: Bool,
        outcome: PowerOutcome?
    ) {
        self.platform = platform
        self.onBattery = onBattery
        self.lowPowerModeActive = lowPowerModeActive
        self.lowPowerModeBattery = lowPowerModeBattery
        self.changed = changed
        self.outcome = outcome
    }
}

public struct PowerPrivilege: Codable, Sendable, Equatable {
    public let user: String
    public let path: String
    public let allowed: [String]
    public let rule: String

    public init(user: String, path: String, allowed: [String], rule: String) {
        self.user = user
        self.path = path
        self.allowed = allowed
        self.rule = rule
    }
}
