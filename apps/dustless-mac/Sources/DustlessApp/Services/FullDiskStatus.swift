import DustlessKit

enum FullDiskStatus: Equatable {
    case notChecked
    case waiting
    case unreadable(Int)
    case clear

    static func of(report: ScanReport?, permission: ScanStore.ScanPermission) -> FullDiskStatus {
        if permission == .waiting { return .waiting }
        guard let report else { return .notChecked }
        let count = report.unscannableSummary.noAccess
        return count > 0 ? .unreadable(count) : .clear
    }

    var symbol: String {
        switch self {
        case .notChecked: "questionmark.circle"
        case .waiting: "hourglass"
        case .unreadable: "exclamationmark.triangle.fill"
        case .clear: "checkmark.circle"
        }
    }

    var titleKey: String {
        switch self {
        case .notChecked: "onboardingFdaUnknown"
        case .waiting: "scanPermissionWaitingTitle"
        case .unreadable: "scanPermissionRequiredTitle"
        case .clear: "onboardingFdaClear"
        }
    }

    var bodyKey: String {
        switch self {
        case .notChecked: "onboardingFdaUnknownBody"
        case .waiting: "scanPermissionWaitingBody"
        case .unreadable: "onboardingFdaDenied"
        case .clear: "onboardingFdaClearBody"
        }
    }
}
