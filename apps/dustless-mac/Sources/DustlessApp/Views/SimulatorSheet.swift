import DustlessKit
import SwiftUI

struct SimulatorSheet: View {
    @ObservedObject var control: SimulatorControl

    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        ZStack {
            if let result = control.result {
                SimulatorResultView(result: result, onClose: { control.dismiss() })
                    .transition(.resultCard(reduceMotion))
            } else {
                SimulatorReviewView(
                    devices: control.report?.devices ?? [],
                    totalBytes: control.report?.totalBytes ?? 0,
                    partial: control.report?.hasUnmeasuredDevice ?? false,
                    isDeleting: control.isDeleting,
                    actionError: control.actionError,
                    onCancel: { control.dismiss() },
                    onConfirm: { Task { await control.deleteUnavailable() } }
                )
                .transition(.opacity)
            }
        }
        .animation(Motion.gated(reduceMotion, Motion.section), value: control.result != nil)
        .frame(minWidth: 620, idealWidth: 680, minHeight: 440, idealHeight: 540)
        .background(Theme.Palette.surface)
    }
}

struct SimulatorReviewView: View {
    let devices: [SimulatorDevice]
    let totalBytes: UInt64
    let partial: Bool
    let isDeleting: Bool
    let actionError: L10nText?
    let onCancel: () -> Void
    let onConfirm: () -> Void

    @EnvironmentObject private var settings: AppSettings

    private var totalText: String { (partial ? "≥ " : "") + ByteFormat.string(totalBytes) }

    var body: some View {
        VStack(spacing: 0) {
            header
            Divider().overlay(Theme.Palette.hairline)
            list
            Divider().overlay(Theme.Palette.hairline)
            footer
        }
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s) {
            HStack(spacing: Theme.Space.s) {
                Image(systemName: "exclamationmark.triangle.fill")
                    .foregroundStyle(Theme.Palette.warning)
                    .accessibilityHidden(true)
                Text(settings.t("simSheetTitle"))
                    .font(Theme.Font.section)
                    .accessibilityIdentifier("simulators.title")
                Spacer(minLength: Theme.Space.s)
                TierBadge(tier: .yellow)
            }
            Text(settings.t("simSheetBody"))
                .font(Theme.Font.body)
                .foregroundStyle(Theme.Palette.textSecondary)
                .fixedSize(horizontal: false, vertical: true)
            Text(settings.t("simSheetQuit"))
                .font(Theme.Font.body)
                .foregroundStyle(Theme.Palette.textSecondary)
                .fixedSize(horizontal: false, vertical: true)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(Theme.Space.l)
    }

    private var list: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                ForEach(devices) { device in
                    row(device)
                    Divider().overlay(Theme.Palette.hairline).opacity(0.5)
                }
            }
        }
        .accessibilityIdentifier("simulators.list")
    }

    private func row(_ device: SimulatorDevice) -> some View {
        HStack(alignment: .top, spacing: Theme.Space.m) {
            VStack(alignment: .leading, spacing: 3) {
                Text(device.name.isEmpty ? device.udid : device.name)
                    .font(Theme.Font.label)
                    .foregroundStyle(Theme.Palette.textPrimary)
                    .lineLimit(1)
                    .truncationMode(.middle)
                Text(SimulatorRuntime.label(device.runtime))
                    .font(Theme.Font.caption)
                    .foregroundStyle(Theme.Palette.textSecondary)
                Text(device.udid)
                    .font(Theme.Font.mono)
                    .foregroundStyle(Theme.Palette.textMuted)
                    .textSelection(.enabled)
                    .lineLimit(1)
                    .truncationMode(.middle)
            }
            Spacer(minLength: Theme.Space.m)
            Text(device.bytes.map { ByteFormat.string($0) } ?? "—")
                .font(Theme.Font.number())
                .foregroundStyle(Theme.Palette.textPrimary)
                .frame(width: Theme.Size.byteColumn, alignment: .trailing)
        }
        .padding(.vertical, Theme.Space.s)
        .padding(.horizontal, Theme.Space.l)
        .frame(minHeight: Theme.Size.row)
        .contentShape(.rect)
        .pathContextMenu(device.path)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("simulators.device.\(device.udid)")
    }

    private var footer: some View {
        VStack(spacing: Theme.Space.m) {
            HStack {
                Text(settings.t("totalLabel"))
                    .font(Theme.Font.label)
                    .foregroundStyle(Theme.Palette.textSecondary)
                Spacer()
                Text(totalText)
                    .font(Theme.Font.metric)
                    .foregroundStyle(Theme.Palette.textPrimary)
            }
            .accessibilityElement(children: .combine)
            .accessibilityLabel(settings.t("confirmTotal", ["amount": totalText]))
            .accessibilityIdentifier("simulators.total")

            if let actionError {
                Text(settings.text(actionError))
                    .font(Theme.Font.caption)
                    .foregroundStyle(Theme.Palette.danger)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("simulators.actionError")
            }

            HStack(spacing: Theme.Space.m) {
                Button(settings.t("confirmCancel"), action: onCancel)
                    .buttonStyle(SecondaryButtonStyle())
                    .keyboardShortcut(.cancelAction)
                    .disabled(isDeleting)
                    .accessibilityIdentifier("simulators.cancel")
                Spacer()
                if isDeleting {
                    ProgressView().controlSize(.small)
                }
                DestructiveButton(
                    help: settings.t("simDeleteHelp"),
                    hint: settings.t("simDeleteHelp"),
                    action: onConfirm
                ) {
                    Text(settings.t(isDeleting ? "simDeleting" : "simDeleteButton", [
                        "count": "\(devices.count)",
                        "size": totalText,
                    ]))
                    .frame(minWidth: 190)
                }
                .disabled(isDeleting || devices.isEmpty)
                .accessibilityIdentifier("simulators.confirm")
            }
        }
        .padding(Theme.Space.l)
        .background(.ultraThinMaterial)
    }
}

struct SimulatorResultView: View {
    let result: SimulatorDeletion
    let onClose: () -> Void

    @EnvironmentObject private var settings: AppSettings
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var landed = false

    var body: some View {
        VStack(spacing: 0) {
            VStack(alignment: .leading, spacing: Theme.Space.m) {
                header
                explanation
                if !result.outcomes.isEmpty { headline }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(Theme.Space.l)
            Divider().overlay(Theme.Palette.hairline)
            list
            Divider().overlay(Theme.Palette.hairline)
            HStack {
                Spacer()
                Button(settings.t("done"), action: onClose)
                    .buttonStyle(PrimaryButtonStyle())
                    .keyboardShortcut(.cancelAction)
                    .accessibilityIdentifier("simulators.close")
            }
            .padding(Theme.Space.l)
            .background(.ultraThinMaterial)
        }
        .task { landed = true }
        .onAppear { AccessibilityNotification.Announcement(announcement).post() }
        .accessibilityIdentifier("simulators.result")
    }

    private var allDeleted: Bool {
        result.status == .ran && result.outcomes.allSatisfy { $0.status == .deleted }
    }

    private var title: String {
        switch result.status {
        case .refused: settings.t("simResultRefused")
        case .failed: settings.t("simResultFailed")
        case .nothing: settings.t("simResultNothing")
        case .ran: settings.t(allDeleted ? "simResultDone" : "simResultPartial")
        }
    }

    private var explanation: some View {
        Text(explanationText)
            .font(Theme.Font.body)
            .foregroundStyle(Theme.Palette.textSecondary)
            .fixedSize(horizontal: false, vertical: true)
            .textSelection(.enabled)
            .accessibilityIdentifier("simulators.result.detail")
    }

    private var explanationText: String {
        switch result.reason {
        case "simulator_running": settings.t("simReasonRunning")
        case "busy_check_unavailable": settings.t("simReasonUnchecked")
        case "confirm_required": settings.t("simReasonConfirm")
        default:
            result.status == .failed || result.status == .refused
                ? (result.detail.isEmpty ? settings.t("simReasonUnknown") : result.detail)
                : settings.t(result.status == .nothing ? "simReasonNothing" : "simResultNote")
        }
    }

    private var counts: String {
        settings.t("simResultCounts", [
            "deleted": "\(result.count(.deleted))",
            "present": "\(result.count(.stillPresent))",
            "failed": "\(result.count(.failed))",
        ])
    }

    private var announcement: String {
        "\(title). \(result.outcomes.isEmpty ? explanationText : counts)"
    }

    private var header: some View {
        HStack(spacing: Theme.Space.s) {
            Image(systemName: allDeleted || result.status == .nothing ? "checkmark.seal.fill" : "exclamationmark.triangle.fill")
                .foregroundStyle(allDeleted || result.status == .nothing ? Theme.Palette.accent : Theme.Palette.warning)
                .symbolEffect(.bounce, value: reduceMotion ? false : landed)
                .accessibilityHidden(true)
            Text(title)
                .font(Theme.Font.section)
                .accessibilityIdentifier("simulators.result.title")
            Spacer(minLength: Theme.Space.s)
            TierBadge(tier: .yellow, compact: true)
        }
    }

    private var headline: some View {
        HStack(alignment: .firstTextBaseline, spacing: Theme.Space.l) {
            VStack(alignment: .leading, spacing: 2) {
                Text(settings.t("freed"))
                    .font(Theme.Font.caption)
                    .foregroundStyle(Theme.Palette.textSecondary)
                Text(ByteFormat.string(result.freedBytes))
                    .font(Theme.Font.metric)
                    .foregroundStyle(Theme.Palette.textPrimary)
                    .lineLimit(1)
                    .minimumScaleFactor(0.7)
                    .celebrate(on: landed && result.freedBytes > 0)
            }
            Text(counts)
                .font(Theme.Font.small)
                .foregroundStyle(Theme.Palette.textSecondary)
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityIdentifier("simulators.result.counts")
            Spacer(minLength: 0)
        }
        .accessibilityElement(children: .combine)
        .accessibilityLabel("\(settings.t("freed")) \(ByteFormat.string(result.freedBytes)). \(counts)")
    }

    private var list: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                ForEach(result.outcomes) { outcome in
                    row(outcome)
                    Divider().overlay(Theme.Palette.hairline).opacity(0.5)
                }
            }
        }
        .frame(maxHeight: .infinity)
        .accessibilityIdentifier("simulators.result.list")
    }

    private func row(_ outcome: SimulatorDeviceOutcome) -> some View {
        let status = settings.t(statusKey(outcome.status))
        return HStack(alignment: .top, spacing: Theme.Space.m) {
            Image(systemName: symbol(outcome.status))
                .font(.subheadline.weight(.bold))
                .foregroundStyle(tint(outcome.status))
                .frame(width: 14)
                .help(settings.t("outcomeStatus", ["status": status]))
                .accessibilityLabel(settings.t("outcomeStatus", ["status": status]))
            VStack(alignment: .leading, spacing: 3) {
                Text(outcome.name.isEmpty ? outcome.udid : outcome.name)
                    .font(Theme.Font.label)
                    .foregroundStyle(Theme.Palette.textPrimary)
                    .lineLimit(1)
                    .truncationMode(.middle)
                Text(SimulatorRuntime.label(outcome.runtime))
                    .font(Theme.Font.caption)
                    .foregroundStyle(Theme.Palette.textSecondary)
                if let detail = outcome.detail {
                    Text(outcome.status == .stillPresent ? settings.t("simStillPresentDetail") : detail)
                        .font(Theme.Font.caption)
                        .foregroundStyle(Theme.Palette.textMuted)
                        .fixedSize(horizontal: false, vertical: true)
                        .lineLimit(3)
                }
            }
            Spacer(minLength: Theme.Space.m)
            Text(outcome.status == .deleted ? (outcome.bytes.map { ByteFormat.string($0) } ?? "—") : "—")
                .font(Theme.Font.number())
                .foregroundStyle(Theme.Palette.textPrimary)
                .frame(width: Theme.Size.byteColumn, alignment: .trailing)
        }
        .padding(.vertical, Theme.Space.s)
        .padding(.horizontal, Theme.Space.l)
        .frame(minHeight: Theme.Size.row)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("simulators.outcome.\(outcome.status.rawValue).\(outcome.udid)")
    }

    private func symbol(_ status: SimulatorOutcomeStatus) -> String {
        switch status {
        case .deleted: "checkmark.circle.fill"
        case .stillPresent: "minus.circle"
        case .failed: "xmark.octagon.fill"
        }
    }

    private func tint(_ status: SimulatorOutcomeStatus) -> Color {
        switch status {
        case .deleted: Theme.Palette.accent
        case .stillPresent: Theme.Palette.warning
        case .failed: Theme.Palette.danger
        }
    }

    private func statusKey(_ status: SimulatorOutcomeStatus) -> String {
        switch status {
        case .deleted: "deleted"
        case .stillPresent: "simStillPresent"
        case .failed: "failed"
        }
    }
}
