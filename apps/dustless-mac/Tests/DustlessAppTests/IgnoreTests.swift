import Foundation
import Testing
import DustlessKit
@testable import DustlessApp

@Suite("ignore list", .serialized)
struct IgnoreTests {
    private func scanJSON(adding extra: [String: Any]) throws -> Data {
        var object = try #require(JSONSerialization.jsonObject(with: fixture("scan.json")) as? [String: Any])
        for (key, value) in extra { object[key] = value }
        return try JSONSerialization.data(withJSONObject: object)
    }

    @Test func aScanWithoutTheFieldDecodesWithAnUnknownCount() throws {
        let report = try decoded(ScanReport.self, "scan.json")
        #expect(report.ignoredCount == nil)
    }

    @Test func aScanWithTheFieldDecodesTheCount() throws {
        let report = try JSONDecoder().decode(ScanReport.self, from: scanJSON(adding: ["ignoredCount": 3]))
        #expect(report.ignoredCount == 3)
        #expect(report.findings.count == 7)
    }

    @Test func aFutureAdditiveFieldOnTheScanIsIgnored() throws {
        let report = try JSONDecoder().decode(
            ScanReport.self,
            from: scanJSON(adding: ["ignoredCount": 0, "somethingNew": ["a": 1]])
        )
        #expect(report.ignoredCount == 0)
    }

    @Test func theListAndTheChangeDecode() throws {
        let list = try JSONDecoder().decode(IgnoreList.self, from: Data("""
        {"schemaVersion":2,"entries":[
          {"ruleId":"npm.cacache","path":"/Users/me/.npm/_cacache","desc":"npm cache tarball"},
          {"ruleId":"gone.rule","path":"/Users/me/gone","desc":null}]}
        """.utf8))
        #expect(list.entries.count == 2)
        #expect(list.entries[0].desc == "npm cache tarball")
        #expect(list.entries[1].desc == nil)
        #expect(list.entries[0].id != list.entries[1].id)

        let change = try JSONDecoder().decode(IgnoreChange.self, from: Data("""
        {"schemaVersion":2,"changed":false,"entry":{"ruleId":"npm.cacache","path":"/Users/me/.npm/_cacache"}}
        """.utf8))
        #expect(!change.changed)
        #expect(change.entry.desc == nil)
    }

    @Test func recomputingTheTotalsOfAnUntouchedReportReproducesTheEngineNumbers() throws {
        let report = try decoded(ScanReport.self, "scan.json")
        let totals = ScanAccounting.totals(for: report.findings)
        #expect(totals.green.count == report.totals.green.count)
        #expect(totals.green.bytes == report.totals.green.bytes)
        #expect(totals.yellow.count == report.totals.yellow.count)
        #expect(totals.yellow.bytes == report.totals.yellow.bytes)
        #expect(totals.blocked.count == report.totals.blocked.count)
        #expect(totals.blocked.bytes == report.totals.blocked.bytes)
        #expect(totals.green.bytes + totals.yellow.bytes == report.reclaimable)
    }

    @Test func skippingOneFindingDropsItAndMovesTheTotalsByExactlyItsBytes() throws {
        let report = try decoded(ScanReport.self, "scan.json")
        let target = try #require(report.findings.first { $0.ruleId == "npm.cacache" })
        let skipped = report.skipping(IgnoreEntry(ruleId: target.ruleId, path: target.path))
        #expect(skipped.findings.count == report.findings.count - 1)
        #expect(!skipped.findings.contains { $0.path == target.path })
        #expect(skipped.totals.green.count == report.totals.green.count - 1)
        #expect(skipped.totals.green.bytes == report.totals.green.bytes - target.bytes)
        #expect(skipped.totals.yellow.bytes == report.totals.yellow.bytes)
        #expect(skipped.reclaimable == report.reclaimable - target.bytes)
        #expect(skipped.ignoredCount == 1)
    }

    @Test func skippingAddsToAnExistingCount() throws {
        let report = try JSONDecoder().decode(ScanReport.self, from: scanJSON(adding: ["ignoredCount": 2]))
        let target = try #require(report.findings.first)
        #expect(report.skipping(IgnoreEntry(ruleId: target.ruleId, path: target.path)).ignoredCount == 3)
    }

    @Test func anEntryForAnotherRuleChangesNothing() throws {
        let report = try decoded(ScanReport.self, "scan.json")
        let target = try #require(report.findings.first)
        let same = report.skipping(IgnoreEntry(ruleId: "some.other.rule", path: target.path))
        #expect(same.findings.count == report.findings.count)
        #expect(same.ignoredCount == nil)
    }

    @Test func aSkippedParentTakesItsSameRuleChildrenAndNeverACountedTwice() throws {
        let parent = try finding(tier: "green", blocked: false, bytes: 100, path: "/h/a")
        let child = try finding(tier: "green", blocked: false, bytes: 40, path: "/h/a/b")
        let sibling = try finding(tier: "green", blocked: false, bytes: 7, path: "/h/ab")
        let report = ScanReport(
            findings: [parent, child, sibling],
            totals: ScanAccounting.totals(for: [parent, child, sibling]),
            reclaimable: 107,
            freeBefore: 0,
            platform: "mac",
            scannedMs: 1,
            unscannable: [],
            unscannableSummary: UnscannableSummary(absent: 0, noAccess: 0, notSupported: 0, error: 0)
        )
        #expect(report.totals.green.count == 3)
        #expect(report.totals.green.bytes == 107)
        let skipped = report.skipping(IgnoreEntry(ruleId: "r", path: "/h/a/"))
        #expect(skipped.findings.map(\.path) == ["/h/ab"])
        #expect(skipped.totals.green.count == 1)
        #expect(skipped.totals.green.bytes == 7)
        #expect(skipped.reclaimable == 7)
        #expect(skipped.ignoredCount == 2)
    }

    @Test func removingAParentLetsItsNestedChildCountAgain() throws {
        let parent = try finding(tier: "green", blocked: false, bytes: 100, path: "/h/a")
        let child = try finding(tier: "yellow", blocked: false, bytes: 40, path: "/h/a/b")
        let totals = ScanAccounting.totals(for: [parent, child])
        #expect(totals.green.bytes == 100)
        #expect(totals.yellow.bytes == 0)
        #expect(ScanAccounting.totals(for: [child]).yellow.bytes == 40)
    }

    private func script(_ body: String) throws -> URL {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("dustless-ignore-test-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let url = dir.appendingPathComponent("engine.sh")
        try ("#!/bin/sh\n" + body + "\n").write(to: url, atomically: true, encoding: .utf8)
        try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: url.path)
        return url
    }

    @Test func theCommandsCarryTheRuleAndThePathAsSeparateArguments() async throws {
        let recorder = EngineCallRecorder(result: EngineRun(
            data: Data(#"{"schemaVersion":2,"changed":true,"entry":{"ruleId":"r.one","path":"/Users/me/a b"}}"#.utf8),
            status: 0,
            stderr: ""
        ))
        let cli = DustlessCLI(executable: URL(fileURLWithPath: "/bin/echo"), launcher: recorder)
        let added = try await cli.ignoreAdd(ruleId: "r.one", path: "/Users/me/a b")
        #expect(added.changed)
        _ = try await cli.ignoreRemove(ruleId: "r.one", path: "/Users/me/a b")
        let calls = await recorder.calls
        #expect(calls.map(\.arguments) == [
            ["ignore", "add", "r.one", "/Users/me/a b", "--json"],
            ["ignore", "remove", "r.one", "/Users/me/a b", "--json"],
        ])
    }

    @Test func anEngineRefusalReachesTheCallerWithItsOwnMessage() async throws {
        let cli = DustlessCLI(
            executable: try script(#"printf '{"error":"không có rule x"}\n'; exit 1"#),
            timeout: 5
        )
        do {
            _ = try await cli.ignoreAdd(ruleId: "x", path: "/Users/me/x")
            Issue.record("a refused ignore must throw, not report success")
        } catch let error as DustlessError {
            guard case .exited(let status, let message) = error else {
                Issue.record("expected .exited, got \(error)")
                return
            }
            #expect(status == 1)
            #expect(message.contains("không có rule"))
            for language in Lang.allCases {
                #expect(L10n.text(language, error.localized).contains("không có rule"))
            }
        }
    }

    @Test @MainActor func aFailedSkipLeavesTheRowAndShowsTheFailureInline() async throws {
        let store = try TestData.store()
        let report = try #require(store.report)
        let target = try #require(report.findings.first { $0.isDeletableByEngine })
        await store.skip(target, animation: nil)
        #expect(store.report?.findings.count == report.findings.count, "a failed skip must not remove the row")
        #expect(store.report?.ignoredCount == nil, "a failed skip must not claim a skipped item")
        #expect(store.skipFailures[target.id] != nil, "the failure must be kept for the row to show")
        #expect(store.skipping.isEmpty)
    }

    @Test @MainActor func theSettingsListTracksAdditionsAndRemovalsInOrder() {
        let control = IgnoreControl(preview: [IgnoreEntry(ruleId: "b.rule", path: "/Users/me/b")])
        control.didAdd(IgnoreEntry(ruleId: "a.rule", path: "/Users/me/a"))
        control.didAdd(IgnoreEntry(ruleId: "a.rule", path: "/Users/me/a"))
        #expect(control.entries.map(\.ruleId) == ["a.rule", "b.rule"])
        #expect(control.isLoaded)
    }

    @Test func everyNewStringExistsInEveryLanguage() {
        let keys = [
            "reason.ignored", "skipAlways", "skipAlwaysHelp", "skipMore", "skipFailed", "skippedCaption",
            "skippedManage", "skippedManageHelp", "skippedTitle", "skippedNote", "skippedEmpty",
            "skippedLoading", "skippedRemove", "skippedRemoveHelp",
        ]
        for language in Lang.allCases {
            for key in keys {
                let rendered = L10n.render(language, key, ["count": "3 items"])
                #expect(rendered != key, "\(key) is missing in \(language.rawValue)")
            }
        }
        #expect(L10n.render(.en, "skippedCaption", ["count": "3 items"]) == "3 items skipped by your list")
    }
}
