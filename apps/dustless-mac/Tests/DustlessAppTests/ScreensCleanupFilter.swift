import AppKit
import DustlessKit
import Foundation
import SwiftUI
import Testing
@testable import DustlessApp

@MainActor
extension Screens {
    static func cleanupFilterScreens() -> [Screen] {
        [cleanupFiltered(), cleanupNoResults(), cleanupHiddenSelection()]
    }

    private static func filterScreen(
        _ name: String,
        tab: TierTab,
        query: String,
        size: SizeFilter = .any,
        selecting: @escaping @MainActor (ScanReport) -> Set<String>
    ) -> Screen {
        Screen(
            name: name,
            width: 900,
            height: 640,
            stable: false,
            make: { language in
                let settings = TestData.settings(language)
                let report = try TestData.report()
                let store = try TestData.store(report: report, selected: selecting(report))
                store.tierTab = tab
                store.findingsQuery = query
                store.sizeFilter = size
                return AnyView(
                    DetailView(store: store) {}
                        .background(Theme.Palette.ink)
                        .environmentObject(settings)
                        .environmentObject(store)
                )
            }
        )
    }

    private static func cleanupFiltered() -> Screen {
        filterScreen("cleanup-filtered", tab: .review, query: "gradle") { report in
            Set(TierTab.review.findings(in: report).filter { $0.ruleId.hasPrefix("gradle") }.map(\.id))
        }
    }

    private static func cleanupNoResults() -> Screen {
        filterScreen("cleanup-no-results", tab: .safe, query: "no finding has this text", size: .atLeast1GB) { _ in [] }
    }

    private static func cleanupHiddenSelection() -> Screen {
        filterScreen("cleanup-hidden-selection", tab: .safe, query: "npm") { report in
            Set(TierTab.safe.findings(in: report).map(\.id))
        }
    }
}
