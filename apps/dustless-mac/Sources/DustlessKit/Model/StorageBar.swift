import Foundation

public struct StartupVolume: Sendable, Hashable {
    public let total: UInt64
    public let available: UInt64

    public init(total: UInt64, available: UInt64) {
        self.total = total
        self.available = available
    }

    public static func read(path: String = "/") -> StartupVolume? {
        let url = URL(fileURLWithPath: path)
        guard let values = try? url.resourceValues(forKeys: [
            .volumeTotalCapacityKey,
            .volumeAvailableCapacityForImportantUsageKey,
        ]),
            let total = values.volumeTotalCapacity, total > 0,
            let available = values.volumeAvailableCapacityForImportantUsage, available >= 0
        else { return nil }
        return StartupVolume(total: UInt64(total), available: UInt64(available))
    }
}

public struct StorageBarModel: Equatable, Sendable {
    public enum Part: String, CaseIterable, Sendable {
        case others
        case reclaimable
        case green
        case yellow
        case free
    }

    public struct Item: Equatable, Sendable, Identifiable {
        public let part: Part
        public let bytes: UInt64?
        public let fraction: Double
        public let drawFraction: Double

        public var id: Part { part }
    }

    public static let minimumFraction = 0.012
    public static let staleAfter: TimeInterval = 60

    public let items: [Item]

    public var segments: [Item] { items.filter { $0.drawFraction > 0 } }

    public var hasScan: Bool { items.contains { $0.part == .green } }

    public init(volume: StartupVolume?, green: UInt64?, yellow: UInt64?) {
        guard let volume else {
            items = Self.unmeasured(scanned: green != nil && yellow != nil, green: green, yellow: yellow)
            return
        }
        let total = Double(volume.total)
        let free = min(volume.available, volume.total)
        let used = volume.total - free
        let scanned = green != nil && yellow != nil
        let greenBar = min(green ?? 0, used)
        let yellowBar = min(yellow ?? 0, used - greenBar)
        let others = used - greenBar - yellowBar
        var rows: [(Part, UInt64?, UInt64)] = [(.others, others, others)]
        if scanned {
            rows.append((.green, green, greenBar))
            rows.append((.yellow, yellow, yellowBar))
        } else {
            rows.append((.reclaimable, nil, 0))
        }
        rows.append((.free, free, free))
        let fractions = rows.map { Double($0.2) / total }
        let drawn = Self.boosted(fractions)
        items = rows.enumerated().map { index, row in
            Item(part: row.0, bytes: row.1, fraction: fractions[index], drawFraction: drawn[index])
        }
    }

    public func widths(totalWidth: Int) -> [Int] {
        let width = max(0, totalWidth)
        let shown = segments
        var result: [Int] = []
        var used = 0
        for (index, item) in shown.enumerated() {
            let value = index == shown.count - 1
                ? max(0, width - used)
                : min(max(0, width - used), Int((item.drawFraction * Double(width)).rounded(.down)))
            result.append(value)
            used += value
        }
        return result
    }

    private static func unmeasured(scanned: Bool, green: UInt64?, yellow: UInt64?) -> [Item] {
        var parts: [(Part, UInt64?)] = [(.others, nil)]
        if scanned {
            parts.append((.green, green))
            parts.append((.yellow, yellow))
        } else {
            parts.append((.reclaimable, nil))
        }
        parts.append((.free, nil))
        return parts.map { Item(part: $0.0, bytes: $0.1, fraction: 0, drawFraction: 0) }
    }

    private static func boosted(_ fractions: [Double]) -> [Double] {
        let whole = fractions.reduce(0, +)
        let tiny = fractions.indices.filter { fractions[$0] > 0 && fractions[$0] < minimumFraction }
        let restSum = fractions.indices.filter { !tiny.contains($0) }.reduce(0) { $0 + fractions[$1] }
        let room = max(0, whole - Double(tiny.count) * minimumFraction)
        let scale = restSum > 0 ? room / restSum : 0
        return fractions.indices.map { index in
            if tiny.contains(index) { return minimumFraction }
            return fractions[index] * scale
        }
    }
}
