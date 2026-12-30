import Testing
import Foundation
import DustlessKit
@testable import DustlessApp

@Suite("trash restore")
struct TrashRestoreTests {
    private struct Workspace {
        let root: URL
        let trash: URL
        let home: URL

        init() throws {
            root = URL(fileURLWithPath: NSTemporaryDirectory(), isDirectory: true)
                .appendingPathComponent("dustless-undo-\(UUID().uuidString)", isDirectory: true)
            trash = root.appendingPathComponent(".Trash", isDirectory: true)
            home = root.appendingPathComponent("home", isDirectory: true)
            try FileManager.default.createDirectory(at: trash, withIntermediateDirectories: true)
            try FileManager.default.createDirectory(at: home, withIntermediateDirectories: true)
        }

        func put(_ path: String, _ text: String = "x") throws {
            let url = URL(fileURLWithPath: path)
            try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
            try text.write(to: url, atomically: true, encoding: .utf8)
        }

        func text(_ path: String) -> String? {
            try? String(contentsOfFile: path, encoding: .utf8)
        }

        func remove() {
            try? FileManager.default.removeItem(at: root)
        }
    }

    private func report(_ outcomes: [UninstallOutcome]) -> UninstallReport {
        UninstallReport(
            outcomes: outcomes,
            summary: UninstallReport.Summary(trashed: 0, purged: 0, skipped: 0, failed: 0, totalBytes: 0)
        )
    }

    private func trashed(_ original: String, to trash: String) -> UninstallOutcome {
        UninstallOutcome(
            path: original,
            status: .trashed,
            bytes: 1,
            detail: Reason(code: "moved_to_trash", params: ["path": trash])
        )
    }

    @Test func aTrashedItemGoesBackToItsOriginalPath() throws {
        let space = try Workspace()
        defer { space.remove() }
        let original = space.home.path + "/Documents/report.txt"
        let inTrash = space.trash.path + "/report.txt"
        try space.put(inTrash, "payload")
        try FileManager.default.createDirectory(atPath: space.home.path + "/Documents", withIntermediateDirectories: true)
        let outcomes = TrashRestore.restore([TrashedItem(original: original, trash: inTrash)])
        #expect(outcomes.map(\.result) == [.restored])
        #expect(space.text(original) == "payload")
        #expect(!FileManager.default.fileExists(atPath: inTrash))
    }

    @Test func aDirectoryComesBackWithItsContents() throws {
        let space = try Workspace()
        defer { space.remove() }
        let inTrash = space.trash.path + "/Thing.app"
        try space.put(inTrash + "/Contents/Info.plist", "plist")
        let original = space.home.path + "/Thing.app"
        let outcomes = TrashRestore.restore([TrashedItem(original: original, trash: inTrash)])
        #expect(outcomes.map(\.result) == [.restored])
        #expect(space.text(original + "/Contents/Info.plist") == "plist")
    }

    @Test func anExistingOriginalIsNeverOverwritten() throws {
        let space = try Workspace()
        defer { space.remove() }
        let original = space.home.path + "/keep.txt"
        let inTrash = space.trash.path + "/keep.txt"
        try space.put(original, "new")
        try space.put(inTrash, "old")
        let outcomes = TrashRestore.restore([TrashedItem(original: original, trash: inTrash)])
        #expect(outcomes.map(\.result) == [.skipped(.originalExists)])
        #expect(space.text(original) == "new")
        #expect(space.text(inTrash) == "old")
    }

    @Test func aDanglingSymlinkAtTheOriginalCountsAsExisting() throws {
        let space = try Workspace()
        defer { space.remove() }
        let original = space.home.path + "/link"
        let inTrash = space.trash.path + "/link"
        try FileManager.default.createSymbolicLink(atPath: original, withDestinationPath: space.root.path + "/nowhere")
        try space.put(inTrash, "old")
        let outcomes = TrashRestore.restore([TrashedItem(original: original, trash: inTrash)])
        #expect(outcomes.map(\.result) == [.skipped(.originalExists)])
        #expect(space.text(inTrash) == "old")
    }

    @Test func anItemThatLeftTheTrashIsSkipped() throws {
        let space = try Workspace()
        defer { space.remove() }
        let original = space.home.path + "/gone.txt"
        let outcomes = TrashRestore.restore([TrashedItem(original: original, trash: space.trash.path + "/gone.txt")])
        #expect(outcomes.map(\.result) == [.skipped(.trashMissing)])
        #expect(!FileManager.default.fileExists(atPath: original))
    }

    @Test func aMissingParentFolderIsNotRecreated() throws {
        let space = try Workspace()
        defer { space.remove() }
        let inTrash = space.trash.path + "/a.txt"
        try space.put(inTrash)
        let original = space.home.path + "/vanished/a.txt"
        let outcomes = TrashRestore.restore([TrashedItem(original: original, trash: inTrash)])
        #expect(outcomes.map(\.result) == [.skipped(.parentMissing)])
        #expect(!FileManager.default.fileExists(atPath: space.home.path + "/vanished"))
        #expect(space.text(inTrash) == "x")
    }

    @Test func relativePathsAreRefused() throws {
        let outcomes = TrashRestore.restore([TrashedItem(original: "a.txt", trash: "b.txt")])
        #expect(outcomes.map(\.result) == [.skipped(.trashMissing)])
    }

    @Test func eachItemIsJudgedOnItsOwn() throws {
        let space = try Workspace()
        defer { space.remove() }
        let okOriginal = space.home.path + "/ok.txt"
        let okTrash = space.trash.path + "/ok.txt"
        let takenOriginal = space.home.path + "/taken.txt"
        let takenTrash = space.trash.path + "/taken.txt"
        try space.put(okTrash)
        try space.put(takenTrash)
        try space.put(takenOriginal, "occupied")
        let items = [
            TrashedItem(original: takenOriginal, trash: takenTrash),
            TrashedItem(original: okOriginal, trash: okTrash),
            TrashedItem(original: space.home.path + "/absent.txt", trash: space.trash.path + "/absent.txt"),
        ]
        let outcomes = TrashRestore.restore(items)
        #expect(outcomes.map(\.result) == [.skipped(.originalExists), .restored, .skipped(.trashMissing)])
        #expect(outcomes.map(\.item) == items)
        let summary = RestoreSummary(outcomes)
        #expect(summary.restored == 1 && summary.skipped == 2 && summary.failed == 0)
    }

    @Test func aMoveTheSystemRefusesIsReportedAsFailed() throws {
        let space = try Workspace()
        defer { space.remove() }
        let locked = space.home.appendingPathComponent("locked", isDirectory: true)
        try FileManager.default.createDirectory(at: locked, withIntermediateDirectories: true)
        let inTrash = space.trash.path + "/f.txt"
        try space.put(inTrash)
        try FileManager.default.setAttributes([.posixPermissions: 0o500], ofItemAtPath: locked.path)
        defer { try? FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: locked.path) }
        let outcomes = TrashRestore.restore([TrashedItem(original: locked.path + "/f.txt", trash: inTrash)])
        guard case .failed(let detail) = outcomes[0].result else {
            Issue.record("expected a failure, got \(outcomes[0].result)")
            return
        }
        #expect(!detail.isEmpty)
        #expect(space.text(inTrash) == "x")
    }

    @Test func onlyTrashedOutcomesWithADestinationCanBeUndone() {
        let purged = UninstallOutcome(path: "/p", status: .purged, bytes: 1, detail: Reason(code: "purged"))
        let skipped = UninstallOutcome(path: "/s", status: .skipped, bytes: 0, detail: Reason(code: "not_found"))
        let failed = UninstallOutcome(path: "/f", status: .failed, bytes: 0, detail: Reason(code: "changed"))
        let bare = UninstallOutcome(path: "/bare", status: .trashed, bytes: 1, detail: nil)
        let report = report([trashed("/a", to: "/t/a"), purged, skipped, failed, bare, trashed("/b", to: "/t/b.1")])
        #expect(report.trashedItems == [
            TrashedItem(original: "/a", trash: "/t/a"),
            TrashedItem(original: "/b", trash: "/t/b.1"),
        ])
        #expect(report.purgedCount == 1)
    }

    @Test func theEngineFixtureExposesItsTrashDestinations() throws {
        let report = try decoded(UninstallReport.self, "uninstall.json")
        #expect(report.trashedItems.map(\.trash) == ["/Users/test/.Trash/TestApp.app", "/Users/test/.Trash/TestApp.1"])
        #expect(report.trashedItems.map(\.original) == [
            "/Applications/TestApp.app",
            "/Users/test/Library/Application Support/TestApp",
        ])
    }

    @Test @MainActor func theUndoIsOfferedUntilTheWindowEndsAndThenDisappears() async throws {
        let undo = UndoController()
        undo.offer(report([trashed("/a", to: "/t/a")]), window: .milliseconds(80))
        #expect(undo.isOffered)
        for _ in 0..<100 where undo.isOffered {
            try await Task.sleep(for: .milliseconds(20))
        }
        #expect(!undo.isOffered)
        #expect(undo.outcomes == nil)
    }

    @Test @MainActor func nothingIsOfferedForDirectDeletes() {
        let undo = UndoController()
        let purged = UninstallOutcome(path: "/p", status: .purged, bytes: 1, detail: Reason(code: "purged"))
        undo.offer(report([purged]))
        #expect(!undo.isOffered)
    }

    @Test @MainActor func undoingRestoresTheItemsAndReportsEachOutcome() async throws {
        let space = try Workspace()
        defer { space.remove() }
        let original = space.home.path + "/a.txt"
        let inTrash = space.trash.path + "/a.txt"
        try space.put(inTrash, "payload")
        let undo = UndoController()
        undo.offer(report([
            trashed(original, to: inTrash),
            trashed(space.home.path + "/b.txt", to: space.trash.path + "/b.txt"),
        ]))
        await undo.undo()
        #expect(space.text(original) == "payload")
        #expect(undo.restoredAny)
        #expect(!undo.isOffered)
        #expect(undo.outcomes?.map(\.result) == [.restored, .skipped(.trashMissing)])
        await undo.undo()
        #expect(undo.outcomes?.count == 2)
    }

    @Test @MainActor func closingTheResultWithdrawsTheOffer() {
        let undo = UndoController()
        undo.offer(report([trashed("/a", to: "/t/a")]))
        #expect(undo.isOffered)
        undo.clear()
        #expect(!undo.isOffered)
        #expect(undo.outcomes == nil)
    }
}
