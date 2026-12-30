import DustlessKit
import Foundation
import Testing
@testable import DustlessApp

@Suite("simulator model")
struct SimulatorModelTests {
    @Test func decodesTheListingTheEngineWrites() throws {
        let report = try decoded(SimulatorReport.self, "simulators.json")
        #expect(report.status == .ok)
        #expect(report.message == nil)
        #expect(report.deletion == nil, "a read-only listing carries no deletion")
        #expect(report.devices.count == 4)
        let first = try #require(report.devices.first)
        #expect(first.name == "iPhone 14 Pro")
        #expect(first.udid == "1B6F1E2C-0A4D-4E55-9C11-2F8A6D3B7A01")
        #expect(first.path.hasSuffix("/CoreSimulator/Devices/\(first.udid)"))
        #expect(first.availabilityError?.contains("runtime profile not found") == true)
        #expect(report.totalBytes == report.devices.compactMap(\.bytes).reduce(0, +))
    }

    @Test func aDeviceThatWasNotMeasuredKeepsNilAndMarksTheTotalPartial() throws {
        let report = try decoded(SimulatorReport.self, "simulators.json")
        #expect(report.devices.last?.bytes == nil)
        #expect(report.hasUnmeasuredDevice)
    }

    @Test func decodesAMixedDeletionWithEveryPerDeviceOutcome() throws {
        let report = try decoded(SimulatorReport.self, "simulators-deleted.json")
        let deletion = try #require(report.deletion)
        #expect(deletion.status == .ran)
        #expect(deletion.outcomes.map(\.status) == [.deleted, .stillPresent, .failed, .deleted])
        #expect(deletion.count(.deleted) == 2)
        #expect(deletion.count(.stillPresent) == 1)
        #expect(deletion.count(.failed) == 1)
        #expect(deletion.freedBytes == 5_368_709_120, "only the measured, deleted device counts as freed")
        #expect(deletion.outcomes[3].bytes == nil)
        #expect(report.devices.count == 2, "the report after deleting lists only what is still there")
    }

    @Test func decodesARefusalBecauseSimulatorIsRunning() throws {
        let report = try decoded(SimulatorReport.self, "simulators-refused.json")
        let deletion = try #require(report.deletion)
        #expect(deletion.status == .refused)
        #expect(deletion.reason == "simulator_running")
        #expect(deletion.outcomes.isEmpty)
        #expect(report.devices.count == 4, "a refusal keeps the preview")
    }

    @Test func decodesTheUnsupportedAndNothingToDeleteShapes() throws {
        let unsupported = try JSONDecoder().decode(SimulatorReport.self, from: Data(#"""
        {"platform":"linux","status":"unsupported","message":"Simulators only exist on macOS","devices":[],"totalBytes":0,"deletion":null}
        """#.utf8))
        #expect(unsupported.status == .unsupported)
        let none = try JSONDecoder().decode(SimulatorReport.self, from: Data(#"""
        {"platform":"mac","status":"ok","message":null,"devices":[],"totalBytes":0,
         "deletion":{"status":"none","reason":null,"detail":"no unavailable simulators","outcomes":[],"freedBytes":0}}
        """#.utf8))
        #expect(none.deletion?.status == .nothing)
    }

    @Test func rejectsAStatusItDoesNotKnowRatherThanGuessing() {
        #expect(throws: (any Error).self) {
            try JSONDecoder().decode(SimulatorReport.self, from: Data(#"""
            {"platform":"mac","status":"maybe","message":null,"devices":[],"totalBytes":0,"deletion":null}
            """#.utf8))
        }
    }

    @Test func runtimeIdentifiersReadAsPlatformAndVersion() {
        #expect(SimulatorRuntime.label("com.apple.CoreSimulator.SimRuntime.iOS-16-0") == "iOS 16.0")
        #expect(SimulatorRuntime.label("com.apple.CoreSimulator.SimRuntime.watchOS-9-4-1") == "watchOS 9.4.1")
        #expect(SimulatorRuntime.label("com.apple.CoreSimulator.SimRuntime.xrOS-1-0") == "visionOS 1.0")
        #expect(SimulatorRuntime.label("com.apple.CoreSimulator.SimRuntime.tvOS-17-0") == "tvOS 17.0")
        #expect(SimulatorRuntime.label("com.apple.CoreSimulator.SimRuntime.Odd") == "Odd")
        #expect(SimulatorRuntime.label("something.else") == "something.else", "an identifier it does not know is shown as it is")
    }

    @MainActor
    @Test func theCardShowsADashWhileMeasuringAndHidesWhenThereIsNothing() throws {
        #expect(SimulatorControl(phase: .loading).cardState == .measuring)
        let empty = SimulatorReport(platform: "mac", status: .ok, message: nil, devices: [], totalBytes: 0, deletion: nil)
        #expect(SimulatorControl(report: empty).cardState == .hidden)
        let listing = try decoded(SimulatorReport.self, "simulators.json")
        let control = SimulatorControl(report: listing)
        #expect(control.cardState == .devices(count: 4, bytes: listing.totalBytes, partial: true))
        #expect(control.canReview)
    }

    @MainActor
    @Test func everyFailureShapeHasItsOwnQuietOrInlineState() {
        func report(_ status: SimulatorStatus, _ message: String?) -> SimulatorReport {
            SimulatorReport(platform: "mac", status: status, message: message, devices: [], totalBytes: 0, deletion: nil)
        }
        #expect(SimulatorControl(report: report(.unsupported, nil)).cardState == .unsupported)
        #expect(SimulatorControl(report: report(.unavailable, "no tools")).cardState == .unavailable)
        #expect(SimulatorControl(report: report(.error, "boom")).cardState == .failed(L10nText("simStatusError", ["detail": "boom"])))
        let engine = L10nText("errGeneric", ["detail": "x"])
        #expect(SimulatorControl(error: engine).cardState == .failed(engine))
        #expect(!SimulatorControl(report: report(.error, "boom")).canReview, "nothing can be reviewed when the list could not be read")
    }

    @MainActor
    @Test func everySimulatorStringExistsInEveryLanguage() throws {
        let keys = [
            "simCardTitle", "simCardMeasuring", "simCardHint", "simCardHintPartial", "simReview", "simReviewHelp",
            "simUnsupported", "simUnavailable", "simFailedTitle", "simStatusError", "simSheetTitle", "simSheetBody",
            "simSheetQuit", "simDeleteButton", "simDeleting", "simDeleteHelp", "simResultDone", "simResultPartial",
            "simResultFailed", "simResultRefused", "simResultNothing", "simReasonRunning", "simReasonUnchecked",
            "simReasonConfirm", "simReasonUnknown", "simReasonNothing", "simResultNote", "simResultCounts",
            "simStillPresent", "simStillPresentDetail",
        ]
        for language in Lang.allCases {
            let table = L10n.table(language)
            for key in keys {
                #expect(table[key]?.isEmpty == false, "\(key) is missing in \(language.rawValue)")
            }
        }
        #expect(L10n.render(.en, "simCardTitle", ["count": "3", "size": "8.0 GB"]) == "Unavailable simulators: 3 · 8.0 GB")
    }
}
