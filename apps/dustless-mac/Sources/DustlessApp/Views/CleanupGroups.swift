import DustlessKit
import SwiftUI

struct RuleGroup: Identifiable, Equatable {
    let ruleId: String
    let findings: [Finding]

    var id: String { "group:\(ruleId)" }
    var bytes: UInt64 { findings.reduce(0) { $0 + $1.bytes } }
    var deletable: [Finding] { findings.filter(\.isDeletableByEngine) }

    static func == (lhs: RuleGroup, rhs: RuleGroup) -> Bool {
        lhs.ruleId == rhs.ruleId && lhs.findings.map(\.id) == rhs.findings.map(\.id)
    }

    static func make(_ findings: [Finding]) -> [RuleGroup] {
        var order: [String] = []
        var buckets: [String: [Finding]] = [:]
        for finding in findings {
            if buckets[finding.ruleId] == nil {
                order.append(finding.ruleId)
                buckets[finding.ruleId] = []
            }
            buckets[finding.ruleId]?.append(finding)
        }
        return order.map { RuleGroup(ruleId: $0, findings: buckets[$0] ?? []) }
    }
}

enum GroupSelection: Equatable {
    case none
    case some
    case all
    case locked

    static func of(_ group: RuleGroup, selection: Set<String>) -> GroupSelection {
        let deletable = group.deletable
        guard !deletable.isEmpty else { return .locked }
        let chosen = deletable.filter { selection.contains($0.id) }.count
        if chosen == 0 { return .none }
        return chosen == deletable.count ? .all : .some
    }

    var symbol: String {
        switch self {
        case .none: return "circle"
        case .some: return "minus.circle.fill"
        case .all: return "checkmark.circle.fill"
        case .locked: return "lock.fill"
        }
    }
}

enum CleanupItem: Identifiable {
    case group(RuleGroup)
    case finding(Finding, nested: Bool)

    var id: String {
        switch self {
        case .group(let group): return group.id
        case .finding(let finding, _): return finding.id
        }
    }

    static func visible(_ groups: [RuleGroup], collapsed: Set<String>) -> [CleanupItem] {
        var items: [CleanupItem] = []
        for group in groups {
            if group.findings.count == 1, let only = group.findings.first {
                items.append(.finding(only, nested: false))
                continue
            }
            items.append(.group(group))
            if !collapsed.contains(group.ruleId) {
                items.append(contentsOf: group.findings.map { .finding($0, nested: true) })
            }
        }
        return items
    }
}

struct RuleGroupHeader: View {
    let group: RuleGroup
    let state: GroupSelection
    let isExpanded: Bool
    let isCursor: Bool
    let onToggleSelection: () -> Void
    let onToggleExpanded: () -> Void

    @EnvironmentObject private var settings: AppSettings
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var hovered = false

    private var title: String {
        group.findings.first.map { RuleText.description(of: $0, lang: settings.language) } ?? group.ruleId
    }

    var body: some View {
        HStack(spacing: Theme.Space.m) {
            selectionControl
            Button(action: onToggleExpanded) {
                HStack(spacing: Theme.Space.s) {
                    Image(systemName: "chevron.right")
                        .font(.system(size: 10, weight: .bold))
                        .foregroundStyle(Theme.Palette.textMuted)
                        .rotationEffect(.degrees(isExpanded ? 90 : 0))
                        .frame(width: 12)
                    if let first = group.findings.first {
                        TierBadge(tier: first.effectiveTier, compact: true)
                    }
                    Text(title)
                        .font(Theme.Font.label)
                        .foregroundStyle(Theme.Palette.textPrimary)
                        .lineLimit(1)
                        .truncationMode(.middle)
                    Text(settings.itemCount(group.findings.count))
                        .font(Theme.Font.caption)
                        .foregroundStyle(Theme.Palette.textMuted)
                        .padding(.horizontal, 6)
                        .padding(.vertical, 1)
                        .background(Theme.Palette.hover, in: .capsule)
                    Spacer(minLength: Theme.Space.s)
                    Text(ByteFormat.string(group.bytes))
                        .font(Theme.Font.number(.semibold, size: 13))
                        .foregroundStyle(Theme.Palette.textPrimary)
                        .frame(width: Theme.Size.byteColumn, alignment: .trailing)
                        .measuredChange(group.bytes)
                }
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .help(settings.t(isExpanded ? "groupCollapse" : "groupExpand"))
            .accessibilityLabel("\(title), \(settings.itemCount(group.findings.count)), \(ByteFormat.string(group.bytes))")
            .accessibilityValue(settings.t(isExpanded ? "groupCollapse" : "groupExpand"))
            .accessibilityIdentifier("cleanup.group.expand.\(group.ruleId)")
        }
        .padding(.vertical, 8)
        .padding(.horizontal, Theme.Space.m)
        .frame(minHeight: 40)
        .background(hovered ? Theme.Palette.hover : Theme.Palette.surface, in: .rect(cornerRadius: Theme.Radius.row))
        .cursorRing(isCursor)
        .animation(Motion.gated(reduceMotion, Motion.control), value: isExpanded)
        .animation(Motion.gated(reduceMotion, Motion.micro), value: hovered)
        .onHover { hovered = $0 }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("cleanup.group.\(group.ruleId)")
    }

    @ViewBuilder
    private var selectionControl: some View {
        if state == .locked {
            Image(systemName: GroupSelection.locked.symbol)
                .font(.system(size: 12, weight: .semibold))
                .foregroundStyle(Theme.Palette.textMuted)
                .frame(width: 22, height: 22)
                .accessibilityLabel(settings.t("lockedNeverDeleted"))
        } else {
            Button(action: onToggleSelection) {
                Image(systemName: state.symbol)
                    .font(.system(size: 16, weight: .medium))
                    .foregroundStyle(state == .none ? Theme.Palette.textMuted : Theme.Palette.accent)
                    .contentTransition(reduceMotion ? .identity : .symbolEffect(.replace))
                    .symbolEffect(.bounce, value: reduceMotion ? GroupSelection.none : state)
                    .frame(width: 22, height: 22)
            }
            .buttonStyle(.plain)
            .help(settings.t(state == .all ? "groupDeselect" : "groupSelect"))
            .accessibilityLabel(settings.t(state == .all ? "groupDeselect" : "groupSelect"))
            .accessibilityValue(state == .some ? settings.t("groupPartial") : settings.t(state == .all ? "includedLabel" : "excludedLabel"))
            .accessibilityIdentifier("cleanup.group.toggle.\(group.ruleId)")
        }
    }
}

struct CursorRing: ViewModifier {
    let active: Bool

    func body(content: Content) -> some View {
        content.overlay {
            RoundedRectangle(cornerRadius: Theme.Radius.row)
                .strokeBorder(Theme.Palette.accent.opacity(active ? 0.9 : 0), lineWidth: 1.5)
                .allowsHitTesting(false)
        }
    }
}

extension View {
    func cursorRing(_ active: Bool) -> some View {
        modifier(CursorRing(active: active))
    }
}
