import DustlessKit
import SwiftUI

struct FindingRow: View {
    let finding: Finding
    let isSelected: Bool
    let onToggle: () -> Void
    var isCursor = false
    var nested = false
    var onSkip: (() -> Void)?
    var skipError: L10nText?
    var isSkipping = false

    @EnvironmentObject private var settings: AppSettings
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var hovered = false

    private var deletable: Bool { finding.isDeletableByEngine }

    var body: some View {
        HStack(alignment: .top, spacing: Theme.Space.m) {
            control
            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: Theme.Space.s) {
                    TierBadge(tier: finding.effectiveTier, compact: true)
                    Text(RuleText.description(of: finding, lang: settings.language))
                        .font(Theme.Font.label)
                        .foregroundStyle(Theme.Palette.textPrimary)
                        .lineLimit(1)
                        .truncationMode(.middle)
                    Spacer(minLength: Theme.Space.s)
                    Text(ByteFormat.string(finding.bytes))
                        .font(Theme.Font.number(.semibold, size: 13))
                        .foregroundStyle(deletable ? Theme.Palette.textPrimary : Theme.Palette.textSecondary)
                        .frame(width: Theme.Size.byteColumn, alignment: .trailing)
                    Text(settings.age(finding.ageDays))
                        .font(Theme.Font.caption)
                        .foregroundStyle(Theme.Palette.textMuted)
                        .frame(width: 56, alignment: .trailing)
                    skipMenu
                }

                HStack(spacing: 6) {
                    Text(finding.ruleId)
                        .font(Theme.Font.mono)
                        .foregroundStyle(Theme.Palette.textMuted)
                        .lineLimit(1)
                    Text("·")
                        .foregroundStyle(Theme.Palette.textMuted)
                    PathText(path: finding.path, font: Theme.Font.caption)
                }

                if let reasonText {
                    HStack(alignment: .firstTextBaseline, spacing: 5) {
                        Image(systemName: "info.circle")
                            .font(.subheadline)
                        Text(reasonText)
                            .fixedSize(horizontal: false, vertical: true)
                            .lineLimit(2)
                    }
                    .font(Theme.Font.caption)
                    .foregroundStyle(finding.effectiveTier == .blocked ? Color(nsColor: .systemRed) : Theme.Palette.textSecondary)
                }

                if let skipError {
                    HStack(alignment: .firstTextBaseline, spacing: 5) {
                        Image(systemName: "exclamationmark.triangle.fill")
                            .font(.subheadline)
                        Text("\(settings.t("skipFailed")) \(settings.text(skipError))")
                            .fixedSize(horizontal: false, vertical: true)
                            .lineLimit(3)
                    }
                    .font(Theme.Font.caption)
                    .foregroundStyle(Theme.Palette.warning)
                    .accessibilityIdentifier("cleanup.skip.error.\(finding.path)")
                }
            }
        }
        .padding(.vertical, 9)
        .padding(.horizontal, Theme.Space.m)
        .padding(.leading, nested ? Theme.Space.l : 0)
        .frame(minHeight: Theme.Size.row)
        .background(
            isSelected && deletable ? Theme.Palette.selection : (hovered ? Theme.Palette.hover : Color.clear),
            in: .rect(cornerRadius: Theme.Radius.row)
        )
        .overlay(alignment: .leading) {
            Capsule()
                .fill(finding.effectiveTier.tint)
                .frame(width: isSelected && deletable ? 2.5 : 0)
                .padding(.vertical, 10)
                .padding(.leading, nested ? Theme.Space.l : 0)
        }
        .cursorRing(isCursor)
        .animation(Motion.gated(reduceMotion, Motion.micro), value: hovered)
        .animation(Motion.gated(reduceMotion, Motion.control), value: isSelected)
        .contentShape(.rect)
        .onHover { hovered = $0 }
        .pathContextMenu(finding.path, onSkip: onSkip)
        .accessibilityElement(children: .contain)
    }

    @ViewBuilder
    private var skipMenu: some View {
        if let onSkip {
            Menu {
                Button(settings.t("skipAlways"), systemImage: "eye.slash", action: onSkip)
                    .help(settings.t("skipAlwaysHelp"))
                    .accessibilityIdentifier("cleanup.skip.\(finding.path)")
            } label: {
                Image(systemName: "ellipsis.circle")
                    .font(.system(size: 14, weight: .regular))
                    .foregroundStyle(Theme.Palette.textMuted)
                    .frame(width: 22, height: 22)
            }
            .menuStyle(.borderlessButton)
            .menuIndicator(.hidden)
            .fixedSize()
            .disabled(isSkipping)
            .help(settings.t("skipMore"))
            .accessibilityLabel(settings.t("skipMore"))
            .accessibilityIdentifier("cleanup.skip.menu.\(finding.path)")
        }
    }

    @ViewBuilder
    private var control: some View {
        if deletable {
            Button(action: onToggle) {
                Image(systemName: isSelected ? "checkmark.circle.fill" : "circle")
                    .font(.system(size: 16, weight: .medium))
                    .foregroundStyle(isSelected ? Theme.Palette.accent : Theme.Palette.textMuted)
                    .contentTransition(reduceMotion ? .identity : .symbolEffect(.replace))
                    .symbolEffect(.bounce, value: reduceMotion ? false : isSelected)
                    .frame(width: 22, height: 22)
            }
            .buttonStyle(.plain)
            .help(settings.t(isSelected ? "includeInCleanup" : "excludeFromCleanup"))
            .accessibilityLabel(settings.t(isSelected ? "includedLabel" : "excludedLabel"))
            .accessibilityAddTraits(isSelected ? [.isButton, .isSelected] : .isButton)
            .accessibilityIdentifier("cleanup.toggle.\(finding.path)")
        } else {
            Image(systemName: "lock.fill")
                .font(.system(size: 12, weight: .semibold))
                .foregroundStyle(Theme.Palette.textMuted)
                .frame(width: 22, height: 22)
                .help(settings.t("lockedTooltip"))
                .accessibilityLabel(settings.t("lockedNeverDeleted"))
                .accessibilityIdentifier("cleanup.locked.\(finding.path)")
        }
    }

    private var reasonText: String? {
        if !finding.note.isEmpty {
            return ReasonText.text(finding.note, lang: settings.language)
        }
        if !deletable {
            return settings.tierExplanation(finding.effectiveTier)
        }
        return nil
    }
}
