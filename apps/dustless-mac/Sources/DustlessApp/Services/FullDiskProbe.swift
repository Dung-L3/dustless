import Foundation

enum FullDiskAccess: Equatable {
    case granted
    case denied
    case unknown

    static let settingsURL = "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles"

    var titleKey: String {
        switch self {
        case .granted: "fdaOnTitle"
        case .denied: "fdaOffTitle"
        case .unknown: "fdaUnknownTitle"
        }
    }

    var bodyKey: String {
        switch self {
        case .granted: "fdaOnBody"
        case .denied: "fdaOffBody"
        case .unknown: "fdaUnknownBody"
        }
    }

    var symbol: String {
        switch self {
        case .granted: "checkmark.circle"
        case .denied: "exclamationmark.triangle.fill"
        case .unknown: "questionmark.circle"
        }
    }
}

struct FullDiskProbe: Sendable {
    enum Attempt: Equatable {
        case opened
        case failed(Int32)
    }

    var open: @Sendable (String) -> Attempt

    static let candidates = [
        "Library/Application Support/com.apple.TCC/TCC.db",
        "Library/Safari/Bookmarks.plist",
        "Library/Containers/com.apple.stocks",
    ]

    static let live = FullDiskProbe { path in
        let fd = Darwin.open(path, O_RDONLY)
        if fd >= 0 {
            Darwin.close(fd)
            return .opened
        }
        return .failed(errno)
    }

    func run(home: String = NSHomeDirectory()) -> FullDiskAccess {
        var result = FullDiskAccess.unknown
        for relative in Self.candidates {
            switch open(home + "/" + relative) {
            case .opened:
                return .granted
            case .failed(let code) where code == EPERM || code == EACCES:
                result = .denied
            case .failed:
                continue
            }
        }
        return result
    }
}
