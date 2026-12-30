import DustlessKit
import SwiftUI

struct SimulatorCleanupSection: View {
    let scannedAt: Date?
    let isBusy: Bool

    @StateObject private var control = SimulatorControl()

    var body: some View {
        SimulatorCard(control: control, isBusy: isBusy)
            .task(id: scannedAt) { await control.load() }
            .sheet(isPresented: $control.showingSheet) {
                SimulatorSheet(control: control)
                    .onExitCommand { control.dismiss() }
            }
    }
}

struct SimulatorCard: View {
    @ObservedObject var control: SimulatorControl
    let isBusy: Bool

    @EnvironmentObject private var settings: AppSettings
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        content
            .animation(Motion.gated(reduceMotion, Motion.section), value: control.cardState)
    }

    @ViewBuilder
    private var content: some View {
        switch control.cardState {
        case .hidden:
            EmptyView()
        case .measuring:
            card(
                title: settings.t("simCardMeasuring"),
                hint: settings.t("simCardHint"),
                trailing: { ProgressView().controlSize(.small) }
            )
        case .devices(let count, let bytes, let partial):
            card(
                title: settings.t("simCardTitle", [
                    "count": "\(count)",
                    "size": (partial ? "≥ " : "") + ByteFormat.string(bytes),
                ]),
                hint: settings.t(partial ? "simCardHintPartial" : "simCardHint"),
                trailing: { reviewButton }
            )
        case .unsupported:
            note(settings.t("simUnsupported"))
        case .unavailable:
            note(settings.t("simUnavailable"))
        case .failed(let text):
            failure(text)
        }
    }

    private var reviewButton: some View {
        Button(settings.t("simReview")) { control.present() }
            .buttonStyle(SecondaryButtonStyle())
            .disabled(isBusy || !control.canReview)
            .help(settings.t("simReviewHelp"))
            .accessibilityLabel(settings.t("simReviewHelp"))
            .accessibilityIdentifier("cleanup.simulators.review")
    }

    private func card<Trailing: View>(
        title: String,
        hint: String,
        @ViewBuilder trailing: () -> Trailing
    ) -> some View {
        HStack(alignment: .center, spacing: Theme.Space.m) {
            Image(systemName: "iphone.slash")
                .font(.system(size: 14, weight: .semibold))
                .foregroundStyle(Theme.Palette.warning)
                .frame(width: 20)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                    .font(Theme.Font.label)
                    .foregroundStyle(Theme.Palette.textPrimary)
                    .lineLimit(1)
                    .truncationMode(.tail)
                    .measuredChange(title)
                    .accessibilityIdentifier("cleanup.simulators.title")
                Text(hint)
                    .font(Theme.Font.caption)
                    .foregroundStyle(Theme.Palette.textMuted)
                    .lineLimit(2)
                    .fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: Theme.Space.s)
            trailing()
        }
        .padding(.horizontal, Theme.Space.m)
        .padding(.vertical, Theme.Space.s)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Theme.Palette.raised, in: .rect(cornerRadius: Theme.Radius.row))
        .overlay {
            RoundedRectangle(cornerRadius: Theme.Radius.row, style: .continuous)
                .stroke(Theme.Palette.hairline, lineWidth: 1)
        }
        .padding(.horizontal, Theme.Space.page)
        .padding(.top, Theme.Space.s)
        .transition(.disclosure(reduceMotion))
        .accessibilityElement(children: .contain)
        .accessibilityLabel(title)
        .accessibilityIdentifier("cleanup.simulators")
    }

    private func note(_ text: String) -> some View {
        HStack(spacing: Theme.Space.s) {
            Image(systemName: "info.circle")
                .font(.subheadline)
                .foregroundStyle(Theme.Palette.textMuted)
                .accessibilityHidden(true)
            Text(text)
                .font(Theme.Font.caption)
                .foregroundStyle(Theme.Palette.textMuted)
                .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
        }
        .padding(.horizontal, Theme.Space.page)
        .padding(.top, Theme.Space.s)
        .transition(.disclosure(reduceMotion))
        .accessibilityElement(children: .combine)
        .accessibilityLabel(text)
        .accessibilityIdentifier("cleanup.simulators.unsupported")
    }

    private func failure(_ text: L10nText) -> some View {
        HStack(alignment: .top, spacing: Theme.Space.s) {
            Image(systemName: "exclamationmark.triangle.fill")
                .font(.subheadline)
                .foregroundStyle(Theme.Palette.warning)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: Theme.Space.xs) {
                Text(settings.t("simFailedTitle"))
                    .font(Theme.Font.label)
                    .foregroundStyle(Theme.Palette.textPrimary)
                Text(settings.text(text))
                    .font(Theme.Font.caption)
                    .foregroundStyle(Theme.Palette.textSecondary)
                    .fixedSize(horizontal: false, vertical: true)
                    .lineLimit(4)
                    .textSelection(.enabled)
                    .accessibilityIdentifier("cleanup.simulators.error")
            }
            Spacer(minLength: Theme.Space.s)
            Button(settings.t("retry")) { Task { await control.load() } }
                .buttonStyle(SecondaryButtonStyle())
                .accessibilityLabel(settings.t("retry"))
                .accessibilityIdentifier("cleanup.simulators.retry")
        }
        .padding(.horizontal, Theme.Space.m)
        .padding(.vertical, Theme.Space.s)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Theme.Palette.warningFill, in: .rect(cornerRadius: Theme.Radius.row))
        .padding(.horizontal, Theme.Space.page)
        .padding(.top, Theme.Space.s)
        .transition(.disclosure(reduceMotion))
        .accessibilityIdentifier("cleanup.simulators.failed")
    }
}
