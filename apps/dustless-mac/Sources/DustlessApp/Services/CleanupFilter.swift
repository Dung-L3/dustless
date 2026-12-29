import DustlessKit
import Foundation

enum SizeFilter: String, CaseIterable, Identifiable {
    case any
    case atLeast100MB
    case atLeast1GB

    var id: String { rawValue }

    var minimumBytes: UInt64 {
        switch self {
        case .any: 0
        case .atLeast100MB: 100 * 1024 * 1024
        case .atLeast1GB: 1024 * 1024 * 1024
        }
    }

    var labelKey: String {
        switch self {
        case .any: "filterSizeAny"
        case .atLeast100MB: "filterSize100MB"
        case .atLeast1GB: "filterSize1GB"
        }
    }
}

struct CleanupFilter: Equatable {
    var query = ""
    var size: SizeFilter = .any

    var needle: String { Self.fold(query.trimmingCharacters(in: .whitespacesAndNewlines)) }

    var isActive: Bool { !needle.isEmpty || size != .any }

    static func fold(_ text: String) -> String {
        text.folding(options: [.caseInsensitive, .diacriticInsensitive], locale: nil)
    }

    func matches(_ finding: Finding, lang: Lang) -> Bool {
        guard finding.bytes >= size.minimumBytes else { return false }
        let needle = needle
        guard !needle.isEmpty else { return true }
        return Self.fold(finding.path).contains(needle)
            || Self.fold(finding.ruleId).contains(needle)
            || Self.fold(RuleText.description(of: finding, lang: lang)).contains(needle)
    }

    func apply(_ findings: [Finding], lang: Lang) -> [Finding] {
        guard isActive else { return findings }
        return findings.filter { matches($0, lang: lang) }
    }

    static func hiddenSelectedCount(selected: [Finding], visible: [Finding]) -> Int {
        let shown = Set(visible.map(\.id))
        return selected.filter { !shown.contains($0.id) }.count
    }
}
