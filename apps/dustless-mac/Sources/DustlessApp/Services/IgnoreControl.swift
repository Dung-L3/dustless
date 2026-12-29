import DustlessKit
import Foundation

@MainActor
final class IgnoreControl: ObservableObject {
    static let shared = IgnoreControl()

    @Published private(set) var entries: [IgnoreEntry] = []
    @Published private(set) var isLoaded = false
    @Published private(set) var removing: String?
    @Published private(set) var error: L10nText?
    @Published private(set) var removals = 0

    init(preview: [IgnoreEntry]? = nil) {
        guard let preview else { return }
        entries = preview
        isLoaded = true
    }

    func refresh() async {
        do {
            let list = try await DustlessCLI.resolve().ignoreList()
            entries = list.entries
            isLoaded = true
            error = nil
        } catch {
            self.error = ScanStore.describe(error)
            isLoaded = true
        }
    }

    func remove(_ entry: IgnoreEntry) async {
        guard removing == nil else { return }
        removing = entry.id
        defer { removing = nil }
        do {
            let change = try await DustlessCLI.resolve().ignoreRemove(ruleId: entry.ruleId, path: entry.path)
            entries.removeAll { $0.ruleId == change.entry.ruleId && $0.path == change.entry.path }
            error = nil
            removals += 1
        } catch {
            self.error = ScanStore.describe(error)
        }
    }

    func didAdd(_ entry: IgnoreEntry) {
        guard !entries.contains(where: { $0.ruleId == entry.ruleId && $0.path == entry.path }) else { return }
        entries.append(entry)
        entries.sort { ($0.ruleId, $0.path) < ($1.ruleId, $1.path) }
    }
}
