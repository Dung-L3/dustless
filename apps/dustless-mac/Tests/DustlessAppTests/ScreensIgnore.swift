import AppKit
import DustlessKit
import Foundation
import SwiftUI
import Testing
@testable import DustlessApp

@MainActor
extension Screens {
    private static func skippedSettings(name: String, height: CGFloat, entries: [IgnoreEntry]) -> Screen {
        Screen(
            name: name,
            width: 500,
            height: height,
            stable: true,
            make: { language in
                let settings = TestData.settings(language)
                let store = try TestData.store()
                return AnyView(
                    VStack(alignment: .leading, spacing: PanelStyle.Space.s) {
                        Text(settings.t("skippedTitle"))
                            .font(PanelFont.emphasis(.semibold))
                        IgnoreContent(control: IgnoreControl(preview: entries))
                        Text(settings.t("skippedNote"))
                            .font(PanelFont.caption)
                            .foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    .padding(PanelStyle.Space.l)
                    .frame(maxHeight: .infinity, alignment: .top)
                    .environmentObject(settings)
                    .environmentObject(store)
                )
            }
        )
    }

    static func ignoreScreens() -> [Screen] {
        [cleanupSkip(), settingsSkippedEmpty(), settingsSkipped()]
    }

    static func settingsSkippedEmpty() -> Screen {
        skippedSettings(name: "settings-skipped-empty", height: 170, entries: [])
    }

    static func settingsSkipped() -> Screen {
        skippedSettings(
            name: "settings-skipped",
            height: 330,
            entries: [
                IgnoreEntry(ruleId: "npm.cacache", path: FileManager.default.homeDirectoryForCurrentUser.path + "/.npm/_cacache", desc: "npm cache tarball"),
                IgnoreEntry(
                    ruleId: "project.node_modules",
                    path: FileManager.default.homeDirectoryForCurrentUser.path
                        + "/Projects/a-very-long-client-name/another-long-folder/services/payments-gateway/node_modules",
                    desc: "node_modules"
                ),
                IgnoreEntry(ruleId: "gone.rule", path: "/Users/someone/projects/old/build", desc: nil),
            ]
        )
    }

    static func cleanupSkip() -> Screen {
        Screen(
            name: "cleanup-skip",
            width: 900,
            height: 300,
            stable: true,
            make: { language in
                let settings = TestData.settings(language)
                let store = try TestData.store()
                let report = try #require(store.report)
                let rows = Array(report.findings.prefix(2))
                return AnyView(
                    VStack(spacing: 2) {
                        SkippedCaption(count: 3)
                        ForEach(Array(rows.enumerated()), id: \.element.id) { index, finding in
                            FindingRow(
                                finding: finding,
                                isSelected: false,
                                onToggle: {},
                                onSkip: {},
                                skipError: index == 0 ? nil : L10nText("errExitedDetail", ["status": "1", "detail": "không có rule \"x\""])
                            )
                        }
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
