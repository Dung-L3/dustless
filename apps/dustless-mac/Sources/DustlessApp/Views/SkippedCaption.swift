import DustlessKit
import SwiftUI

struct SkippedCaption: View {
    let count: Int

    @EnvironmentObject private var settings: AppSettings
    @Environment(\.openSettings) private var openSettings

    var body: some View {
        HStack(spacing: Theme.Space.s) {
            Image(systemName: "eye.slash")
                .font(.system(size: 11, weight: .regular))
                .accessibilityHidden(true)
            Text(settings.t("skippedCaption", ["count": settings.itemCount(count)]))
                .lineLimit(1)
                .truncationMode(.tail)
                .accessibilityIdentifier("cleanup.skipped.text")
            Button(settings.t("skippedManage")) { openSettings() }
                .buttonStyle(.link)
                .help(settings.t("skippedManageHelp"))
                .accessibilityLabel(settings.t("skippedManage"))
                .accessibilityHint(settings.t("skippedManageHelp"))
                .accessibilityIdentifier("cleanup.skipped.manage")
            Spacer(minLength: 0)
        }
        .font(Theme.Font.caption)
        .foregroundStyle(Theme.Palette.textMuted)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("cleanup.skipped")
    }
}
