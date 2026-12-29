import AppKit
import DustlessKit
import Foundation
import SwiftUI
import Testing
@testable import DustlessApp

@MainActor
extension Screens {
    static func undoScreens() -> [Screen] {
        [storageResultUndo(), storageResultUndone()]
    }

    private static func storageResultUndo() -> Screen {
        Screen(
            name: "storage-result-undo",
            width: 900,
            height: 420,
            stable: true,
            make: { language in
                let settings = TestData.settings(language)
                let store = try TestData.store()
                let report = try TestData.uninstallReport()
                return AnyView(
                    StorageResultCard(
                        report: report,
                        title: settings.t("appsUninstalled"),
                        undo: UndoController(items: report.trashedItems),
                        onUndo: {},
                        onClose: {}
                    )
                    .frame(maxHeight: .infinity, alignment: .top)
                    .environmentObject(settings)
                    .environmentObject(store)
                )
            }
        )
    }

    private static func storageResultUndone() -> Screen {
        Screen(
            name: "storage-result-undone",
            width: 900,
            height: 420,
            stable: true,
            make: { language in
                let settings = TestData.settings(language)
                let store = try TestData.store()
                let report = try TestData.uninstallReport()
                let items = report.trashedItems
                let outcomes = [
                    RestoreOutcome(item: items[0], result: .restored),
                    RestoreOutcome(item: items[1], result: .skipped(.originalExists)),
                ]
                return AnyView(
                    StorageResultCard(
                        report: report,
                        title: settings.t("appsUninstalled"),
                        undo: UndoController(items: items, outcomes: outcomes),
                        onUndo: {},
                        onClose: {}
                    )
                    .frame(maxHeight: .infinity, alignment: .top)
                    .environmentObject(settings)
                    .environmentObject(store)
                )
            }
        )
    }
}
