import DustlessKit
import Foundation

@MainActor
final class UndoController: ObservableObject {
    static let window = Swift.Duration.seconds(15)

    @Published private(set) var items: [TrashedItem] = []
    @Published private(set) var outcomes: [RestoreOutcome]?
    @Published private(set) var isRestoring = false

    private var expiry: Task<Void, Never>?

    init(items: [TrashedItem] = [], outcomes: [RestoreOutcome]? = nil) {
        self.items = items
        self.outcomes = outcomes
    }

    var isOffered: Bool { !items.isEmpty && outcomes == nil }

    var restoredAny: Bool {
        outcomes?.contains { $0.result == .restored } ?? false
    }

    func offer(_ report: UninstallReport, window: Swift.Duration = UndoController.window) {
        clear()
        let trashed = report.trashedItems
        guard !trashed.isEmpty else { return }
        items = trashed
        expiry = Task { [weak self] in
            try? await Task.sleep(for: window)
            guard !Task.isCancelled else { return }
            self?.items = []
        }
    }

    func clear() {
        expiry?.cancel()
        expiry = nil
        items = []
        outcomes = nil
    }

    func undo() async {
        guard isOffered, !isRestoring else { return }
        expiry?.cancel()
        expiry = nil
        isRestoring = true
        let pending = items
        outcomes = await Task.detached { TrashRestore.restore(pending) }.value
        isRestoring = false
    }
}
