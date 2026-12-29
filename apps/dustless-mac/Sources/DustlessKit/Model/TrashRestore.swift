import Foundation

public struct TrashedItem: Sendable, Hashable, Identifiable {
    public let original: String
    public let trash: String

    public var id: String { original }

    public init(original: String, trash: String) {
        self.original = original
        self.trash = trash
    }
}

public extension UninstallReport {
    var trashedItems: [TrashedItem] {
        outcomes.compactMap { outcome in
            guard outcome.status == .trashed, let trash = outcome.detail?.params?["path"] else { return nil }
            return TrashedItem(original: outcome.path, trash: trash)
        }
    }

    var purgedCount: Int {
        outcomes.filter { $0.status == .purged }.count
    }
}

public struct RestoreOutcome: Sendable, Hashable, Identifiable {
    public enum SkipReason: String, Sendable, Hashable {
        case originalExists
        case trashMissing
        case parentMissing
    }

    public enum Result: Sendable, Hashable {
        case restored
        case skipped(SkipReason)
        case failed(String)
    }

    public let item: TrashedItem
    public let result: Result

    public var id: String { item.id }

    public init(item: TrashedItem, result: Result) {
        self.item = item
        self.result = result
    }
}

public struct RestoreSummary: Sendable, Hashable {
    public let restored: Int
    public let skipped: Int
    public let failed: Int

    public init(_ outcomes: [RestoreOutcome]) {
        var restored = 0
        var skipped = 0
        var failed = 0
        for outcome in outcomes {
            switch outcome.result {
            case .restored: restored += 1
            case .skipped: skipped += 1
            case .failed: failed += 1
            }
        }
        self.restored = restored
        self.skipped = skipped
        self.failed = failed
    }
}

public enum TrashRestore {
    public static func restore(_ items: [TrashedItem]) -> [RestoreOutcome] {
        let manager = FileManager.default
        return items.map { RestoreOutcome(item: $0, result: restore($0, manager)) }
    }

    private static func present(_ path: String, _ manager: FileManager) -> Bool {
        (try? manager.attributesOfItem(atPath: path)) != nil
    }

    private static func restore(_ item: TrashedItem, _ manager: FileManager) -> RestoreOutcome.Result {
        guard item.trash.hasPrefix("/"), item.original.hasPrefix("/"), present(item.trash, manager) else {
            return .skipped(.trashMissing)
        }
        guard !present(item.original, manager) else { return .skipped(.originalExists) }
        let parent = (item.original as NSString).deletingLastPathComponent
        var isDirectory: ObjCBool = false
        guard manager.fileExists(atPath: parent, isDirectory: &isDirectory), isDirectory.boolValue else {
            return .skipped(.parentMissing)
        }
        do {
            try manager.moveItem(atPath: item.trash, toPath: item.original)
            return .restored
        } catch {
            return .failed(error.localizedDescription)
        }
    }
}
