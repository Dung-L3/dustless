import Testing
import Foundation
import DustlessKit
@testable import DustlessApp

@Suite("cleanup filter")
struct CleanupFilterTests {
    private func make(
        ruleId: String = "custom.rule",
        tier: String = "green",
        blocked: Bool = false,
        bytes: UInt64 = 10,
        path: String,
        desc: String = "A custom cache"
    ) throws -> Finding {
        try JSONDecoder().decode(Finding.self, from: Data("""
        {"ruleId":"\(ruleId)","tier":"\(tier)","desc":"\(desc)","path":"\(path)","bytes":\(bytes),
         "mtime":0,"atime":0,"ageDays":10,"verified":\(!blocked),"blocked":\(blocked),"note":[]}
        """.utf8))
    }

    private func sample() throws -> [Finding] {
        [
            try make(ruleId: "npm.cacache", bytes: 200 * 1024 * 1024, path: "/Users/a/.npm/_cacache", desc: "npm cache"),
            try make(ruleId: "docker.data", tier: "yellow", bytes: 3 * 1024 * 1024 * 1024, path: "/Users/a/Library/Containers/Docker", desc: "Docker data"),
            try make(ruleId: "cafe.cache", bytes: 5 * 1024 * 1024, path: "/Users/a/Thư mục/Café", desc: "Café cache"),
        ]
    }

    @Test func anInactiveFilterKeepsEverythingInOrder() throws {
        let findings = try sample()
        let filter = CleanupFilter()
        #expect(!filter.isActive)
        #expect(filter.apply(findings, lang: .en).map(\.id) == findings.map(\.id))
    }

    @Test func aQueryMatchesPathRuleAndDescriptionIgnoringCase() throws {
        let findings = try sample()
        #expect(CleanupFilter(query: "CACACHE").apply(findings, lang: .en).map(\.ruleId) == ["npm.cacache"])
        #expect(CleanupFilter(query: "library/containers").apply(findings, lang: .en).map(\.ruleId) == ["docker.data"])
        #expect(CleanupFilter(query: "docker DATA").apply(findings, lang: .en).map(\.ruleId) == ["docker.data"])
        #expect(CleanupFilter(query: "docker.da").apply(findings, lang: .en).map(\.ruleId) == ["docker.data"])
    }

    @Test func aQueryIgnoresDiacriticsInBothDirections() throws {
        let findings = try sample()
        #expect(CleanupFilter(query: "cafe").apply(findings, lang: .en).map(\.ruleId) == ["cafe.cache"])
        #expect(CleanupFilter(query: "CAFÉ").apply(findings, lang: .en).map(\.ruleId) == ["cafe.cache"])
        #expect(CleanupFilter(query: "thu muc").apply(findings, lang: .en).map(\.ruleId) == ["cafe.cache"])
        #expect(CleanupFilter(query: "thư mục").apply(findings, lang: .en).map(\.ruleId) == ["cafe.cache"])
    }

    @Test func surroundingWhitespaceDoesNotMakeAnInactiveFilterActive() throws {
        #expect(!CleanupFilter(query: "   ").isActive)
        #expect(CleanupFilter(query: "  npm ").apply(try sample(), lang: .en).count == 1)
    }

    @Test func theSizeMenuUsesBinaryThresholdsAndIncludesTheBoundary() throws {
        let exact = try make(bytes: 100 * 1024 * 1024, path: "/a")
        let below = try make(bytes: 100 * 1024 * 1024 - 1, path: "/b")
        let big = try make(bytes: 1024 * 1024 * 1024, path: "/c")
        let all = [exact, below, big]
        #expect(CleanupFilter(size: .any).apply(all, lang: .en).count == 3)
        #expect(CleanupFilter(size: .atLeast100MB).apply(all, lang: .en).map(\.path) == ["/a", "/c"])
        #expect(CleanupFilter(size: .atLeast1GB).apply(all, lang: .en).map(\.path) == ["/c"])
    }

    @Test func queryAndSizeCompose() throws {
        let findings = try sample()
        let both = CleanupFilter(query: "cache", size: .atLeast100MB)
        #expect(both.apply(findings, lang: .en).map(\.ruleId) == ["npm.cacache"])
        #expect(CleanupFilter(query: "cafe", size: .atLeast100MB).apply(findings, lang: .en).isEmpty)
        #expect(CleanupFilter(query: "", size: .atLeast1GB).apply(findings, lang: .en).map(\.ruleId) == ["docker.data"])
    }

    @Test func theDescriptionIsMatchedInTheDisplayedLanguage() throws {
        let finding = try make(ruleId: "npm.cacache", path: "/x", desc: "engine text")
        let english = RuleText.description(of: finding, lang: .en)
        let vietnamese = RuleText.description(of: finding, lang: .vi)
        #expect(english != vietnamese)
        #expect(CleanupFilter(query: english).matches(finding, lang: .en))
        #expect(CleanupFilter(query: vietnamese).matches(finding, lang: .vi))
        #expect(!CleanupFilter(query: vietnamese).matches(finding, lang: .en))
    }

    @Test func groupsAndTheKeyboardListAreBuiltFromTheFilteredItemsOnly() throws {
        let findings = [
            try make(ruleId: "r.one", bytes: 1, path: "/a/keep-1"),
            try make(ruleId: "r.one", bytes: 1, path: "/a/drop-2"),
            try make(ruleId: "r.one", bytes: 1, path: "/a/keep-3"),
            try make(ruleId: "r.two", bytes: 1, path: "/b/drop-4"),
        ]
        let visible = CleanupFilter(query: "keep").apply(findings, lang: .en)
        let groups = RuleGroup.make(visible)
        #expect(groups.map(\.ruleId) == ["r.one"])
        let items = CleanupItem.visible(groups, collapsed: [])
        #expect(items.map(\.id) == ["group:r.one", "/a/keep-1", "/a/keep-3"])
        let selection = Set(findings.map(\.id))
        #expect(GroupSelection.of(groups[0], selection: selection) == .all)
        #expect(GroupSelection.of(groups[0], selection: ["/a/keep-1"]) == .some)
    }

    @Test func selectedItemsHiddenByTheFilterAreCounted() throws {
        let findings = try sample()
        let visible = CleanupFilter(query: "npm").apply(findings, lang: .en)
        #expect(CleanupFilter.hiddenSelectedCount(selected: findings, visible: visible) == 2)
        #expect(CleanupFilter.hiddenSelectedCount(selected: visible, visible: visible) == 0)
        #expect(CleanupFilter.hiddenSelectedCount(selected: [], visible: visible) == 0)
    }

    @Test @MainActor func selectAllAndNoneOnlyTouchTheVisibleFindings() throws {
        let report = try TestData.report()
        let store = try TestData.store(report: report, selected: [])
        let filter = CleanupFilter(query: "npm")
        store.selectAll(in: .safe, filter: filter, lang: .en)
        let chosen = store.selection
        #expect(chosen.count == 1)
        #expect(chosen.allSatisfy { $0.contains("npm") })
        store.selectAll(in: .safe)
        #expect(store.selection.count == TierTab.safe.findings(in: report).count)
        store.selectNone(in: .safe, filter: filter, lang: .en)
        #expect(store.selection.count == TierTab.safe.findings(in: report).count - 1)
        #expect(!store.selection.contains(where: { $0.contains("npm") }))
    }

    @Test @MainActor func clearingTheFiltersResetsQueryAndSize() throws {
        let store = try TestData.store()
        store.findingsQuery = "x"
        store.sizeFilter = .atLeast1GB
        #expect(store.cleanupFilter.isActive)
        store.clearFilters()
        #expect(!store.cleanupFilter.isActive)
        #expect(store.findingsQuery.isEmpty)
        #expect(store.sizeFilter == .any)
    }

    @Test @MainActor func deletingStillTargetsEverySelectedFindingWhateverIsVisible() throws {
        let report = try TestData.report()
        let all = TierTab.safe.findings(in: report) + TierTab.review.findings(in: report)
        let ids = Set(all.filter(\.isDeletableByEngine).map(\.id))
        let store = try TestData.store(report: report, selected: ids)
        store.findingsQuery = "npm"
        store.sizeFilter = .atLeast1GB
        #expect(Set(store.selectedFindings.map(\.id)) == ids)
    }
}
