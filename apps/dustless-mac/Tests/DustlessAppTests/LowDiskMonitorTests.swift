import AppKit
import DustlessKit
import Foundation
import SwiftUI
import Testing
@testable import DustlessApp

private final class Cell<Value>: @unchecked Sendable {
    private let lock = NSLock()
    private var stored: Value

    init(_ value: Value) { stored = value }

    var value: Value {
        get { lock.lock(); defer { lock.unlock() }; return stored }
        set { lock.lock(); defer { lock.unlock() }; stored = newValue }
    }
}

private let gib: UInt64 = 1_073_741_824

@Suite("low disk monitor")
struct LowDiskMonitorTests {
    @MainActor
    private func monitor(
        free: Cell<UInt64?>,
        now: Cell<Date>,
        name: String? = "Macintosh HD"
    ) -> LowDiskMonitor {
        LowDiskMonitor(
            provider: { free.value.map { FreeSpaceReading(freeBytes: $0, volumeName: name) } },
            clock: { now.value }
        )
    }

    @Test @MainActor func nothingIsReportedBeforeTheFirstMeasurement() {
        let free = Cell<UInt64?>(1)
        let monitor = monitor(free: free, now: Cell(Date()))
        #expect(monitor.warning(threshold: .gb50) == nil)
    }

    @Test @MainActor func aWarningAppearsOnlyBelowTheThreshold() {
        let free = Cell<UInt64?>(25 * gib)
        let monitor = monitor(free: free, now: Cell(Date()))
        monitor.check()
        #expect(monitor.warning(threshold: .gb20) == nil)
        #expect(monitor.warning(threshold: .gb50)?.freeBytes == 25 * gib)
        free.value = 20 * gib
        monitor.check()
        #expect(monitor.warning(threshold: .gb20) == nil, "exactly the threshold is not below it")
        free.value = 20 * gib - 1
        monitor.check()
        #expect(monitor.warning(threshold: .gb20)?.freeBytes == 20 * gib - 1)
        #expect(monitor.warning(threshold: .gb10) == nil)
        free.value = 8 * gib
        monitor.check()
        #expect(monitor.warning(threshold: .gb10)?.volumeName == "Macintosh HD")
    }

    @Test @MainActor func crossingBackAboveTheThresholdClearsTheWarning() {
        let free = Cell<UInt64?>(5 * gib)
        let monitor = monitor(free: free, now: Cell(Date()))
        monitor.check()
        #expect(monitor.warning(threshold: .gb20) != nil)
        free.value = 40 * gib
        monitor.check()
        #expect(monitor.warning(threshold: .gb20) == nil)
    }

    @Test @MainActor func offNeverWarns() {
        let free = Cell<UInt64?>(0)
        let monitor = monitor(free: free, now: Cell(Date()))
        monitor.check()
        #expect(LowDiskThreshold.off.bytes == nil)
        #expect(monitor.warning(threshold: .off) == nil)
    }

    @Test func thresholdsAreStoredAsWholeGigabytes() {
        #expect(LowDiskThreshold.allCases.map(\.rawValue) == [0, 10, 20, 50])
        #expect(LowDiskThreshold.standard == .gb20)
        #expect(LowDiskThreshold(rawValue: 20)?.bytes == 20 * gib)
        #expect(LowDiskThreshold(rawValue: 7) == nil)
    }

    @Test @MainActor func aFreshReadingIsNotLabelledStale() {
        let now = Cell(Date(timeIntervalSince1970: 1_800_000_000))
        let monitor = monitor(free: Cell(5 * gib), now: now)
        monitor.check()
        now.value = now.value.addingTimeInterval(LowDiskMonitor.interval)
        let warning = monitor.warning(threshold: .gb20)
        #expect(warning?.isStale == false)
        #expect(warning?.measuredAt == Date(timeIntervalSince1970: 1_800_000_000))
    }

    @Test @MainActor func aReadingOlderThanTheIntervalIsLabelledStaleAndKeepsItsTime() {
        let start = Date(timeIntervalSince1970: 1_800_000_000)
        let now = Cell(start)
        let free = Cell<UInt64?>(5 * gib)
        let monitor = monitor(free: free, now: now)
        monitor.check()
        free.value = nil
        now.value = start.addingTimeInterval(LowDiskMonitor.interval + 1)
        monitor.check()
        let warning = monitor.warning(threshold: .gb20)
        #expect(warning?.isStale == true)
        #expect(warning?.measuredAt == start, "a failed read must not refresh the timestamp")
        #expect(warning?.freeBytes == 5 * gib)
    }

    @Test @MainActor func theIntervalIsFifteenMinutesWithTolerance() {
        #expect(LowDiskMonitor.interval == 900)
        #expect(LowDiskMonitor.tolerance > 0 && LowDiskMonitor.tolerance < LowDiskMonitor.interval)
    }

    @Test func theStartupVolumeIsMeasured() throws {
        let reading = try #require(LowDiskMonitor.startupVolume())
        #expect(reading.freeBytes > 0)
    }

    @Test @MainActor func theMessageNamesTheVolumeAndTheMeasuredFreeSpaceInEveryLanguage() {
        let warning = LowDiskWarning(
            freeBytes: 9_019_431_322,
            volumeName: "Macintosh HD",
            measuredAt: Date(),
            isStale: false
        )
        let unnamed = LowDiskWarning(freeBytes: 9_019_431_322, volumeName: nil, measuredAt: Date(), isStale: false)
        for language in Lang.allCases {
            let settings = TestData.settings(language)
            let message = settings.lowDiskMessage(warning)
            #expect(message.contains("8.4 GB") && message.contains("Macintosh HD"), "\(language): \(message)")
            let fallback = settings.lowDiskMessage(unnamed)
            #expect(fallback.contains("8.4 GB") && !fallback.contains("{"), "\(language): \(fallback)")
        }
    }

    @Test func everyLowDiskStringExistsInEveryLanguage() {
        let keys = [
            "menubar.lowDisk.message", "menubar.lowDisk.messageUnnamed", "menubar.lowDisk.measured",
            "menubar.lowDisk.review", "menubar.lowDisk.reviewHelp",
            "settings.lowDisk.title", "settings.lowDisk.footer",
        ] + LowDiskThreshold.allCases.map(\.titleKey)
        for language in Lang.allCases {
            for key in keys {
                #expect(L10n.table(language)[key] != nil, "\(language)/\(key)")
            }
        }
    }

    @Test @MainActor func theBadgedIconDiffersFromThePlainIcon() throws {
        let base = Screens.iconBase()
        func drawn(_ image: NSImage) throws -> ScreenRender.Pixels {
            try ScreenRender.buffer(
                of: Image(nsImage: image).renderingMode(.template).resizable().frame(width: 72, height: 72),
                width: 72,
                height: 72
            )
        }
        let plain = try drawn(base)
        let badged = try drawn(MenuBarIcon.badged(base))
        #expect(badged.width == plain.width && badged.height == plain.height)
        var differing = 0
        for y in 0..<plain.height {
            for x in 0..<plain.width where plain.colour(x: x, y: y).distance(to: badged.colour(x: x, y: y)) > 0 {
                differing += 1
            }
        }
        #expect(differing > 10, "the low-disk icon must differ from the normal one without relying on colour")
    }

    @Test @MainActor func theWarningStripIsDrawnOnlyWhenFreeSpaceIsLow() throws {
        let warning = try ScreenRender.reference(Theme.Palette.warning)
        let plain = try Screens.pixels(Screens.named("menubar"), .en)
        let low = try Screens.pixels(Screens.named("menubar-low-disk"), .en)
        let plainCount = plain.count(matching: warning, tolerance: 30)
        let lowCount = low.count(matching: warning, tolerance: 30)
        #expect(lowCount > plainCount + 20, "the low-disk popover must draw the warning strip: \(lowCount) vs \(plainCount)")
    }

    @Test func theStripNeverStartsAScan() throws {
        let file = appSources.appendingPathComponent("DustlessApp/Views/MenuBarLowDiskStrip.swift")
        let text = try String(contentsOf: file, encoding: .utf8)
        #expect(!text.contains("rescan") && !text.contains("store."), "the strip only opens Cleanup; the user starts the scan")
    }
}
