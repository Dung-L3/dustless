import AppKit
import DustlessKit
import Foundation
import SwiftUI
import Testing
@testable import DustlessApp

@MainActor
extension Screens {
    static func cleanupGroups() -> Screen {
        Screen(
            name: "cleanup-groups",
            width: 900,
            height: 420,
            stable: true,
            make: { language in
                let settings = TestData.settings(language)
                let store = try TestData.store()
                let report = try #require(store.report)
                let deletable = report.findings.filter(\.isDeletableByEngine)
                let open = RuleGroup(ruleId: "fixture.open", findings: Array(deletable.prefix(2)))
                let closed = RuleGroup(ruleId: "fixture.closed", findings: Array(deletable.suffix(2)))
                let chosen: Set<String> = Set(open.findings.prefix(1).map(\.id))
                return AnyView(
                    VStack(spacing: 2) {
                        RuleGroupHeader(
                            group: open,
                            state: GroupSelection.of(open, selection: chosen),
                            isExpanded: true,
                            isCursor: true,
                            onToggleSelection: {},
                            onToggleExpanded: {}
                        )
                        ForEach(open.findings) { finding in
                            FindingRow(
                                finding: finding,
                                isSelected: chosen.contains(finding.id),
                                onToggle: {},
                                nested: true
                            )
                        }
                        RuleGroupHeader(
                            group: closed,
                            state: GroupSelection.of(closed, selection: Set(closed.findings.map(\.id))),
                            isExpanded: false,
                            isCursor: false,
                            onToggleSelection: {},
                            onToggleExpanded: {}
                        )
                    }
                    .padding(Theme.Space.page)
                    .frame(maxHeight: .infinity, alignment: .top)
                    .background(Theme.Palette.ink)
                    .environmentObject(settings)
                    .environmentObject(store)
                )
            }
        )
    }
}
