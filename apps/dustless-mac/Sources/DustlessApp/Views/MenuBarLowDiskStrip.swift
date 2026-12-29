import DustlessKit
import SwiftUI

extension AppSettings {
    func lowDiskMessage(_ warning: LowDiskWarning) -> String {
        let free = ByteFormat.string(warning.freeBytes)
        guard let name = warning.volumeName, !name.isEmpty else {
            return t("menubar.lowDisk.messageUnnamed", ["free": free])
        }
        return t("menubar.lowDisk.message", ["free": free, "volume": name])
    }
}

struct MenuBarLowDiskStrip: View {
    let warning: LowDiskWarning
    let onReview: () -> Void

    @EnvironmentObject private var settings: AppSettings

    var body: some View {
        VStack(alignment: .leading, spacing: PanelStyle.Space.s) {
            HStack(alignment: .top, spacing: PanelStyle.Space.s) {
                Image(systemName: "exclamationmark.triangle.fill")
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundStyle(Theme.Palette.warning)
                    .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 2) {
                    Text(message)
                        .font(PanelFont.emphasis(.semibold))
                        .foregroundStyle(Theme.Palette.textPrimary)
                        .lineLimit(2)
                        .fixedSize(horizontal: false, vertical: true)
                        .help(message)
                        .accessibilityIdentifier("menubar.lowDisk.message")
                    if warning.isStale {
                        Text(settings.t("menubar.lowDisk.measured", ["age": settings.relativeAge(since: warning.measuredAt)]))
                            .font(PanelFont.caption)
                            .foregroundStyle(.secondary)
                            .accessibilityIdentifier("menubar.lowDisk.age")
                    }
                }
                Spacer(minLength: 0)
            }
            Button(action: onReview) {
                Text(settings.t("menubar.lowDisk.review"))
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(SecondaryButtonStyle())
            .help(settings.t("menubar.lowDisk.reviewHelp"))
            .accessibilityLabel(settings.t("menubar.lowDisk.review"))
            .accessibilityHint(settings.t("menubar.lowDisk.reviewHelp"))
            .accessibilityIdentifier("menubar.lowDisk.review")
        }
        .padding(PanelStyle.Space.m)
        .background(Theme.Palette.warningFill, in: .rect(cornerRadius: PanelStyle.radius))
        .overlay {
            RoundedRectangle(cornerRadius: PanelStyle.radius, style: .continuous)
                .stroke(Theme.Palette.warning.opacity(0.35), lineWidth: 1)
        }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("menubar.lowDisk")
    }

    private var message: String { settings.lowDiskMessage(warning) }
}
