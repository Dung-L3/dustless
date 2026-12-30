import AppKit
import DustlessKit
import Foundation
import SwiftUI
import Testing
@testable import DustlessApp

extension Screens {
    static func simulatorScreens() -> [Screen] {
        [simulatorsCard(), simulatorsStates(), simulatorsSheet(), simulatorsResult(), simulatorsRefused()]
    }

    static func simulatorsCard() -> Screen {
        Screen(
            name: "simulators-card",
            width: 900,
            height: 110,
            stable: true,
            make: { language in
                let settings = TestData.settings(language)
                let control = SimulatorControl(report: try decoded(SimulatorReport.self, "simulators.json"))
                return AnyView(
                    SimulatorCard(control: control, isBusy: false)
                        .environmentObject(settings)
                )
            }
        )
    }

    static func simulatorsStates() -> Screen {
        Screen(
            name: "simulators-states",
            width: 900,
            height: 330,
            stable: false,
            make: { language in
                let settings = TestData.settings(language)
                func shell(_ status: SimulatorStatus, _ message: String?) -> SimulatorReport {
                    SimulatorReport(platform: status == .unsupported ? "linux" : "mac", status: status, message: message, devices: [], totalBytes: 0, deletion: nil)
                }
                return AnyView(
                    VStack(spacing: 0) {
                        SimulatorCard(control: SimulatorControl(phase: .loading), isBusy: false)
                        SimulatorCard(control: SimulatorControl(report: shell(.unsupported, "Simulators only exist on macOS")), isBusy: false)
                        SimulatorCard(control: SimulatorControl(report: shell(.unavailable, "Xcode or its command line tools are not installed")), isBusy: false)
                        SimulatorCard(control: SimulatorControl(report: shell(.error, "xcrun simctl returned output that is not simulator JSON")), isBusy: false)
                        SimulatorCard(control: SimulatorControl(error: L10nText("errGeneric", ["detail": "engine not found"])), isBusy: false)
                    }
                    .environmentObject(settings)
                )
            }
        )
    }

    static func simulatorsSheet() -> Screen {
        Screen(
            name: "simulators-sheet",
            width: 680,
            height: 520,
            stable: true,
            make: { language in
                let settings = TestData.settings(language)
                let report = try decoded(SimulatorReport.self, "simulators.json")
                return AnyView(
                    SimulatorReviewView(
                        devices: report.devices,
                        totalBytes: report.totalBytes,
                        partial: report.hasUnmeasuredDevice,
                        isDeleting: false,
                        actionError: nil,
                        onCancel: {},
                        onConfirm: {}
                    )
                    .environmentObject(settings)
                )
            }
        )
    }

    static func simulatorsResult() -> Screen {
        Screen(
            name: "simulators-result",
            width: 680,
            height: 520,
            stable: true,
            make: { language in
                let settings = TestData.settings(language)
                let report = try decoded(SimulatorReport.self, "simulators-deleted.json")
                let deletion = try #require(report.deletion)
                return AnyView(
                    SimulatorResultView(result: deletion, onClose: {})
                        .environmentObject(settings)
                )
            }
        )
    }

    static func simulatorsRefused() -> Screen {
        Screen(
            name: "simulators-refused",
            width: 680,
            height: 360,
            stable: true,
            make: { language in
                let settings = TestData.settings(language)
                let report = try decoded(SimulatorReport.self, "simulators-refused.json")
                let deletion = try #require(report.deletion)
                return AnyView(
                    SimulatorResultView(result: deletion, onClose: {})
                        .environmentObject(settings)
                )
            }
        )
    }
}
