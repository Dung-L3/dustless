import DustlessKit
import SwiftUI

struct CleanupSizeMenu: View {
    @ObservedObject var store: ScanStore
    @EnvironmentObject private var settings: AppSettings

    var body: some View {
        Menu {
            ForEach(SizeFilter.allCases) { option in
                Button {
                    store.sizeFilter = option
                } label: {
                    if store.sizeFilter == option {
                        Label(settings.t(option.labelKey), systemImage: "checkmark")
                    } else {
                        Text(settings.t(option.labelKey))
                    }
                }
                .accessibilityIdentifier("cleanup.filter.size.\(option.rawValue)")
            }
        } label: {
            Label(
                settings.t(store.sizeFilter.labelKey),
                systemImage: store.sizeFilter == .any
                    ? "line.3.horizontal.decrease.circle"
                    : "line.3.horizontal.decrease.circle.fill"
            )
            .font(Theme.Font.label)
        }
        .menuStyle(.borderlessButton)
        .fixedSize()
        .help(settings.t("filterSizeHelp"))
        .accessibilityLabel(settings.t("filterSizeHelp"))
        .accessibilityValue(settings.t(store.sizeFilter.labelKey))
        .accessibilityIdentifier("cleanup.filter.size")
    }
}

struct CleanupNoResultsView: View {
    let onClear: () -> Void

    @EnvironmentObject private var settings: AppSettings

    var body: some View {
        VStack(spacing: Theme.Space.m) {
            Image(systemName: "magnifyingglass")
                .font(.system(size: 28, weight: .light))
                .foregroundStyle(Theme.Palette.textMuted)
            Text(settings.t("filterNoResults"))
                .font(Theme.Font.body)
                .foregroundStyle(Theme.Palette.textSecondary)
                .multilineTextAlignment(.center)
                .frame(maxWidth: 420)
            Button(settings.t("filterClearAll"), action: onClear)
                .buttonStyle(SecondaryButtonStyle())
                .accessibilityIdentifier("cleanup.filter.clear")
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("cleanup.noMatches")
    }
}

struct NoMatchesView: View {
    @EnvironmentObject private var settings: AppSettings

    var body: some View {
        VStack(spacing: Theme.Space.m) {
            Image(systemName: "magnifyingglass")
                .font(.system(size: 28, weight: .light))
                .foregroundStyle(Theme.Palette.textMuted)
            Text(settings.t("noMatches"))
                .font(Theme.Font.body)
                .foregroundStyle(Theme.Palette.textSecondary)
                .multilineTextAlignment(.center)
                .frame(maxWidth: 420)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("cleanup.noMatches")
    }
}
