import AppKit
import Foundation

enum LowDiskThreshold: Int, CaseIterable, Identifiable {
    case off = 0
    case gb10 = 10
    case gb20 = 20
    case gb50 = 50

    static let standard: LowDiskThreshold = .gb20

    var id: Int { rawValue }

    var bytes: UInt64? {
        self == .off ? nil : UInt64(rawValue) * 1_073_741_824
    }

    var titleKey: String {
        switch self {
        case .off: "settings.lowDisk.off"
        case .gb10: "settings.lowDisk.gb10"
        case .gb20: "settings.lowDisk.gb20"
        case .gb50: "settings.lowDisk.gb50"
        }
    }
}

struct FreeSpaceReading: Equatable {
    let freeBytes: UInt64
    let volumeName: String?
}

struct LowDiskWarning: Equatable {
    let freeBytes: UInt64
    let volumeName: String?
    let measuredAt: Date
    let isStale: Bool
}

@MainActor
final class LowDiskMonitor: ObservableObject {
    static let shared = LowDiskMonitor()
    static let interval: TimeInterval = 15 * 60
    static let tolerance: TimeInterval = 60

    typealias Provider = @Sendable () -> FreeSpaceReading?
    typealias Clock = @Sendable () -> Date

    private struct Measured: Equatable {
        let reading: FreeSpaceReading
        let at: Date
    }

    @Published private var latest: Measured?

    private let provider: Provider
    private let clock: Clock
    private var timer: Timer?
    private var wakeObserver: NSObjectProtocol?

    init(provider: @escaping Provider = LowDiskMonitor.startupVolume, clock: @escaping Clock = { Date() }) {
        self.provider = provider
        self.clock = clock
    }

    func start() {
        guard timer == nil else { return }
        check()
        let timer = Timer(timeInterval: Self.interval, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.check() }
        }
        timer.tolerance = Self.tolerance
        RunLoop.main.add(timer, forMode: .common)
        self.timer = timer
        wakeObserver = NSWorkspace.shared.notificationCenter.addObserver(
            forName: NSWorkspace.didWakeNotification,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            Task { @MainActor in self?.check() }
        }
    }

    func check() {
        guard let reading = provider() else { return }
        latest = Measured(reading: reading, at: clock())
    }

    func warning(threshold: LowDiskThreshold) -> LowDiskWarning? {
        guard let limit = threshold.bytes, let latest, latest.reading.freeBytes < limit else { return nil }
        return LowDiskWarning(
            freeBytes: latest.reading.freeBytes,
            volumeName: latest.reading.volumeName,
            measuredAt: latest.at,
            isStale: clock().timeIntervalSince(latest.at) > Self.interval
        )
    }

    nonisolated static func startupVolume() -> FreeSpaceReading? {
        let keys: Set<URLResourceKey> = [
            .volumeAvailableCapacityForImportantUsageKey,
            .volumeAvailableCapacityKey,
            .volumeNameKey,
        ]
        guard let values = try? URL(fileURLWithPath: "/").resourceValues(forKeys: keys) else { return nil }
        let important = values.volumeAvailableCapacityForImportantUsage.flatMap { $0 > 0 ? $0 : nil }
        let plain = values.volumeAvailableCapacity.flatMap { $0 >= 0 ? Int64($0) : nil }
        guard let free = important ?? plain else { return nil }
        return FreeSpaceReading(freeBytes: UInt64(free), volumeName: values.volumeName)
    }
}
