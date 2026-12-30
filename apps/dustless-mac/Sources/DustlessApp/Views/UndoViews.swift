import DustlessKit
import SwiftUI

struct UndoStrip: View {
    @ObservedObject var undo: UndoController
    let onUndo: () -> Void

    @EnvironmentObject private var settings: AppSettings
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        VStack(alignment: .leading, spacing: PanelStyle.Space.s) {
            if undo.isOffered {
                HStack {
                    Button(action: onUndo) {
                        Label(settings.t("undoButton"), systemImage: "arrow.uturn.backward")
                    }
                    .buttonStyle(SecondaryButtonStyle())
                    .disabled(undo.isRestoring)
                    .help(settings.t("undoHelp"))
                    .accessibilityLabel(settings.t("undoButton"))
                    .accessibilityHint(settings.t("undoHelp"))
                    .accessibilityIdentifier("storage.result.undo")
                    Spacer(minLength: 0)
                }
                .transition(.opacity)
            }
            if let outcomes = undo.outcomes {
                UndoOutcomeList(outcomes: outcomes)
                    .transition(.opacity)
            }
        }
        .animation(Motion.gated(reduceMotion, Motion.fade), value: undo.isOffered)
        .animation(Motion.gated(reduceMotion, Motion.fade), value: undo.outcomes)
    }
}

struct UndoOutcomeList: View {
    let outcomes: [RestoreOutcome]

    @EnvironmentObject private var settings: AppSettings

    private var summary: String {
        let counts = RestoreSummary(outcomes)
        return settings.t("undoSummary", [
            "restored": "\(counts.restored)",
            "skipped": "\(counts.skipped)",
            "failed": "\(counts.failed)",
        ])
    }

    var body: some View {
        VStack(alignment: .leading, spacing: PanelStyle.Space.xs) {
            Text(settings.t("undoTitle"))
                .font(PanelFont.emphasis(.semibold))
            Text(summary)
                .font(PanelFont.secondary)
                .foregroundStyle(.secondary)
                .accessibilityIdentifier("storage.undo.summary")
            ForEach(outcomes) { outcome in
                row(outcome)
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("storage.undo.outcomes")
        .onAppear {
            AccessibilityNotification.Announcement(summary).post()
        }
    }

    private func row(_ outcome: RestoreOutcome) -> some View {
        HStack(alignment: .top, spacing: PanelStyle.Space.m) {
            Image(systemName: symbol(outcome.result))
                .font(.subheadline.weight(.bold))
                .foregroundStyle(tint(outcome.result))
                .frame(width: 14)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(outcome.item.original)
                    .font(PanelFont.mono(11.5))
                    .textSelection(.enabled)
                    .fixedSize(horizontal: false, vertical: true)
                    .multilineTextAlignment(.leading)
                Text(message(outcome.result))
                    .font(PanelFont.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: 0)
        }
        .padding(.vertical, 2)
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("storage.undo.outcome.\(kind(outcome.result)).\(outcome.item.original)")
    }

    private func kind(_ result: RestoreOutcome.Result) -> String {
        switch result {
        case .restored: "restored"
        case .skipped: "skipped"
        case .failed: "failed"
        }
    }

    private func symbol(_ result: RestoreOutcome.Result) -> String {
        switch result {
        case .restored: "arrow.uturn.backward.circle.fill"
        case .skipped: "minus.circle"
        case .failed: "xmark.octagon.fill"
        }
    }

    private func tint(_ result: RestoreOutcome.Result) -> Color {
        switch result {
        case .restored: .green
        case .skipped: .secondary
        case .failed: .red
        }
    }

    private func message(_ result: RestoreOutcome.Result) -> String {
        switch result {
        case .restored: settings.t("undoRestored")
        case .skipped(.originalExists): settings.t("undoSkipOriginalExists")
        case .skipped(.trashMissing): settings.t("undoSkipTrashMissing")
        case .skipped(.parentMissing): settings.t("undoSkipParentMissing")
        case .failed(let detail): settings.t("undoFailed", ["detail": detail])
        }
    }
}
