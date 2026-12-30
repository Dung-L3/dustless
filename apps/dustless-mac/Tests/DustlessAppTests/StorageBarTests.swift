import DustlessKit
import Foundation
import Testing
@testable import DustlessApp

@Suite("storage bar")
struct StorageBarTests {
    static let volume = StartupVolume(total: 1_000_000_000_000, available: 400_000_000_000)

    private func check(_ model: StorageBarModel, sourceLocation: SourceLocation = #_sourceLocation) {
        let total = model.items.reduce(0) { $0 + $1.drawFraction }
        #expect(total <= 1 + 1e-9, "draw fractions must not exceed the whole bar, got \(total)", sourceLocation: sourceLocation)
        let truth = model.items.reduce(0) { $0 + $1.fraction }
        #expect(truth <= 1 + 1e-9, "true fractions must not exceed the whole bar, got \(truth)", sourceLocation: sourceLocation)
        for item in model.items {
            #expect(item.fraction >= 0 && item.drawFraction >= 0, "\(item.part) went negative", sourceLocation: sourceLocation)
        }
    }

    @Test func aScannedVolumeSplitsIntoOthersTiersAndFree() {
        let model = StorageBarModel(volume: Self.volume, green: 30_000_000_000, yellow: 20_000_000_000)
        check(model)
        #expect(model.items.map(\.part) == [.others, .green, .yellow, .free])
        #expect(model.items.map(\.bytes) == [550_000_000_000, 30_000_000_000, 20_000_000_000, 400_000_000_000])
        #expect(abs(model.items.reduce(0) { $0 + $1.fraction } - 1) < 1e-9)
    }

    @Test func beforeAScanTheReclaimablePartIsAbsentAndUnmeasured() {
        let model = StorageBarModel(volume: Self.volume, green: nil, yellow: nil)
        check(model)
        #expect(model.items.map(\.part) == [.others, .reclaimable, .free])
        #expect(model.items[1].bytes == nil)
        #expect(!model.segments.contains { $0.part == .reclaimable })
        #expect(!model.hasScan)
    }

    @Test func aTinyReclaimableKeepsAVisibleSegmentAndItsTrueValue() {
        let model = StorageBarModel(volume: Self.volume, green: 3_400_000, yellow: 0)
        check(model)
        let green = model.items[1]
        #expect(green.bytes == 3_400_000)
        #expect(green.fraction < StorageBarModel.minimumFraction)
        #expect(green.drawFraction == StorageBarModel.minimumFraction)
        #expect(model.segments.contains { $0.part == .green })
        #expect(!model.segments.contains { $0.part == .yellow })
        #expect(model.items[2].bytes == 0)
    }

    @Test func reclaimableLargerThanTheUsedSpaceIsClampedInTheBarButNotInTheLegend() {
        let small = StartupVolume(total: 100_000, available: 90_000)
        let model = StorageBarModel(volume: small, green: 80_000, yellow: 40_000)
        check(model)
        #expect(model.items[1].bytes == 80_000)
        #expect(model.items[2].bytes == 40_000)
        #expect(model.items[0].bytes == 0)
        #expect(abs(model.items[1].fraction + model.items[2].fraction - 0.1) < 1e-9)
    }

    @Test func availableLargerThanTheTotalNeverGoesNegative() {
        let odd = StartupVolume(total: 1_000, available: 5_000)
        let model = StorageBarModel(volume: odd, green: nil, yellow: nil)
        check(model)
        #expect(model.items[0].bytes == 0)
        #expect(model.items.last?.bytes == 1_000)
    }

    @Test func aFullVolumeHasNoFreeSegment() {
        let full = StartupVolume(total: 1_000, available: 0)
        let model = StorageBarModel(volume: full, green: 100, yellow: 0)
        check(model)
        #expect(!model.segments.contains { $0.part == .free })
        #expect(model.segments.first?.part == .others)
    }

    @Test func anUnreadableVolumeDrawsNothingAndReportsDashes() {
        let model = StorageBarModel(volume: nil, green: nil, yellow: nil)
        check(model)
        #expect(model.segments.isEmpty)
        #expect(model.items.allSatisfy { $0.bytes == nil })
        #expect(model.widths(totalWidth: 400).isEmpty)
    }

    @Test func widthsFillTheBarExactlyAndNeverGoNegative() {
        let models = [
            StorageBarModel(volume: Self.volume, green: 30_000_000_000, yellow: 20_000_000_000),
            StorageBarModel(volume: Self.volume, green: 3_400_000, yellow: 1),
            StorageBarModel(volume: Self.volume, green: nil, yellow: nil),
        ]
        for model in models {
            for width in [0, 1, 7, 333, 707, 1_001] {
                let widths = model.widths(totalWidth: width)
                #expect(widths.count == model.segments.count)
                #expect(widths.allSatisfy { $0 >= 0 })
                #expect(widths.reduce(0, +) == width, "widths \(widths) must fill \(width) exactly")
            }
        }
    }

    @Test func aTinySegmentStillGetsAtLeastOnePointOnAWideBar() {
        let model = StorageBarModel(volume: Self.volume, green: 3_400_000, yellow: 0)
        let widths = model.widths(totalWidth: 700)
        let index = model.segments.firstIndex { $0.part == .green }
        #expect(index.map { widths[$0] >= 8 } == true)
    }

    @Test func theStartupVolumeIsReadFromTheRealRoot() throws {
        let volume = try #require(StartupVolume.read())
        #expect(volume.total > 0)
        #expect(volume.available <= volume.total)
    }
}

@Suite("full disk status")
struct FullDiskStatusTests {
    @Test @MainActor func noScanIsNotCheckedAndNeverClaimsAccess() {
        #expect(FullDiskStatus.of(report: nil, permission: .none) == .notChecked)
    }

    @Test @MainActor func waitingWinsOverAnOldReport() throws {
        let report = try TestData.report()
        #expect(FullDiskStatus.of(report: report, permission: .waiting) == .waiting)
    }

    @Test @MainActor func aReportWithNoUnreadableRulesIsClear() throws {
        let report = try TestData.report()
        #expect(report.unscannableSummary.noAccess == 0)
        #expect(FullDiskStatus.of(report: report, permission: .none) == .clear)
    }

    @Test @MainActor func unreadableRulesAreCountedFromTheReportNotThePermissionNotice() throws {
        let report = try TestData.report()
        let denied = ScanReport(
            findings: report.findings,
            totals: report.totals,
            reclaimable: report.reclaimable,
            freeBefore: report.freeBefore,
            platform: report.platform,
            scannedMs: report.scannedMs,
            unscannable: report.unscannable,
            unscannableSummary: UnscannableSummary(absent: 0, noAccess: 4, notSupported: 0, error: 0)
        )
        #expect(FullDiskStatus.of(report: denied, permission: .none) == .unreadable(4))
    }
}
