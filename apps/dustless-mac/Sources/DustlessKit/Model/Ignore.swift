import Foundation

public struct IgnoreEntry: Codable, Sendable, Hashable, Identifiable {
    public let ruleId: String
    public let path: String
    public let desc: String?

    public var id: String { "\(ruleId)\u{1F}\(path)" }

    public init(ruleId: String, path: String, desc: String? = nil) {
        self.ruleId = ruleId
        self.path = path
        self.desc = desc
    }
}

public struct IgnoreList: Codable, Sendable {
    public let schemaVersion: Int?
    public let entries: [IgnoreEntry]
}

public struct IgnoreChange: Codable, Sendable {
    public let schemaVersion: Int?
    public let changed: Bool
    public let entry: IgnoreEntry
}

public extension IgnoreEntry {
    func covers(ruleId other: String, path candidate: String) -> Bool {
        guard other == ruleId else { return false }
        let root = ScanAccounting.comparable(path)
        let inner = ScanAccounting.comparable(candidate)
        return inner == root || inner.hasPrefix(root + "/")
    }
}

public enum ScanAccounting {
    static func comparable(_ path: String) -> String {
        var out = ""
        var lastSeparator = false
        for character in path {
            if character == "/" || character == "\\" {
                if !lastSeparator { out.append("/") }
                lastSeparator = true
            } else {
                out.append(character)
                lastSeparator = false
            }
        }
        if out.hasSuffix("/") { out.removeLast() }
        return out
    }

    static func isNested(_ child: String, in parent: String) -> Bool {
        let inner = comparable(child)
        let outer = comparable(parent)
        return inner == outer || inner.hasPrefix(outer + "/")
    }

    public static func totals(for findings: [Finding]) -> TierTotals {
        var counts: [Tier: Int] = [:]
        var bytes: [Tier: UInt64] = [:]
        for finding in findings {
            let bucket: Tier = finding.blocked ? .blocked : finding.tier
            counts[bucket, default: 0] += 1
            bytes[bucket, default: 0] += finding.bytes
        }
        let countable = findings
            .filter { !$0.blocked && ($0.tier == .green || $0.tier == .yellow) }
            .sorted { $0.path.utf16.count < $1.path.utf16.count }
        var claimed: [String] = []
        var counted = Set<String>()
        for finding in countable {
            if claimed.contains(where: { isNested(finding.path, in: $0) }) { continue }
            claimed.append(finding.path)
            counted.insert(finding.path)
        }
        for tier in [Tier.green, Tier.yellow] {
            bytes[tier] = findings
                .filter { $0.tier == tier && !$0.blocked && counted.contains($0.path) }
                .reduce(0) { $0 + $1.bytes }
        }
        func stat(_ tier: Tier) -> TierStat { TierStat(count: counts[tier] ?? 0, bytes: bytes[tier] ?? 0) }
        return TierTotals(green: stat(.green), yellow: stat(.yellow), red: stat(.red), blocked: stat(.blocked))
    }
}

public extension ScanReport {
    func skipping(_ entry: IgnoreEntry) -> ScanReport {
        let kept = findings.filter { !entry.covers(ruleId: $0.ruleId, path: $0.path) }
        let removed = findings.count - kept.count
        guard removed > 0 else { return self }
        let totals = ScanAccounting.totals(for: kept)
        return ScanReport(
            schemaVersion: schemaVersion,
            findings: kept,
            totals: totals,
            reclaimable: totals.green.bytes + totals.yellow.bytes,
            freeBefore: freeBefore,
            platform: platform,
            scannedMs: scannedMs,
            unscannable: unscannable,
            unscannableSummary: unscannableSummary,
            ignoredCount: (ignoredCount ?? 0) + removed
        )
    }
}
