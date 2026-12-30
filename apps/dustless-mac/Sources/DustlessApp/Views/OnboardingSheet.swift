import AppKit
import DustlessKit
import SwiftUI

struct OnboardingSheet: View {
    @ObservedObject var store: ScanStore

    @EnvironmentObject private var settings: AppSettings
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    @State private var page = 0
    @State private var forward = true

    static let pageCount = 3

    init(store: ScanStore, startPage: Int = 0) {
        self.store = store
        _page = State(initialValue: min(max(startPage, 0), Self.pageCount - 1))
    }

    var body: some View {
        VStack(spacing: 0) {
            ZStack {
                content
                    .id(page)
                    .transition(.push(from: forward ? .trailing : .leading))
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .clipped()
            .animation(Motion.gated(reduceMotion, Motion.sheet), value: page)
            Divider()
            footer
        }
        .frame(width: 560, height: 440)
        .background(Theme.Palette.surface)
        .onExitCommand { finish() }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("onboarding.sheet")
    }

    @ViewBuilder
    private var content: some View {
        switch page {
        case 0: welcome
        case 1: tiers
        default: access
        }
    }

    private func pageFrame<Body: View>(
        symbol: String,
        title: String,
        number: Int,
        @ViewBuilder body: () -> Body
    ) -> some View {
        VStack(alignment: .leading, spacing: Theme.Space.l) {
            Image(systemName: symbol)
                .font(.system(size: 26, weight: .medium))
                .foregroundStyle(Theme.Palette.accent)
                .accessibilityHidden(true)
            Text(title)
                .font(Theme.Font.title)
                .foregroundStyle(Theme.Palette.textPrimary)
                .accessibilityAddTraits(.isHeader)
                .accessibilityIdentifier("onboarding.title.\(number)")
            body()
            Spacer(minLength: 0)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(Theme.Space.xxl)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("onboarding.page.\(number)")
    }

    private func paragraph(_ key: String) -> some View {
        Text(settings.t(key))
            .font(Theme.Font.body)
            .foregroundStyle(Theme.Palette.textSecondary)
            .fixedSize(horizontal: false, vertical: true)
    }

    private var welcome: some View {
        pageFrame(symbol: "leaf.fill", title: settings.t("onboardingWelcomeTitle"), number: 1) {
            paragraph("onboardingWelcomeBody")
            paragraph("onboardingWelcomeSafe")
        }
    }

    private var tiers: some View {
        pageFrame(symbol: "square.stack.3d.up", title: settings.t("onboardingTiersTitle"), number: 2) {
            VStack(alignment: .leading, spacing: Theme.Space.m) {
                tierRow(.green, "onboardingTierGreen")
                tierRow(.yellow, "onboardingTierYellow")
                tierRow(.red, "onboardingTierRed")
            }
        }
    }

    private func tierRow(_ tier: Tier, _ key: String) -> some View {
        HStack(alignment: .top, spacing: Theme.Space.m) {
            TierBadge(tier: tier)
                .fixedSize()
                .frame(width: 136, alignment: .leading)
            Text(settings.t(key))
                .font(Theme.Font.body)
                .foregroundStyle(Theme.Palette.textSecondary)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .accessibilityIdentifier("onboarding.tier.\(tier.rawValue)")
    }

    private var status: FullDiskStatus {
        FullDiskStatus.of(report: store.report, permission: store.scanPermission)
    }

    private var access: some View {
        let probe = store.fullDiskAccess
        return pageFrame(symbol: "lock.open.display", title: settings.t("onboardingFdaTitle"), number: 3) {
            paragraph("onboardingFdaBody")
            HStack(alignment: .top, spacing: Theme.Space.m) {
                Image(systemName: probe.symbol)
                    .font(.system(size: 14, weight: .semibold))
                    .foregroundStyle(probe == .granted ? Theme.Palette.accent : Theme.Palette.warning)
                    .frame(width: 18)
                VStack(alignment: .leading, spacing: 3) {
                    Text(settings.t(probe.titleKey))
                        .font(Theme.Font.label)
                        .foregroundStyle(Theme.Palette.textPrimary)
                    Text(settings.t(probe.bodyKey))
                        .font(Theme.Font.caption)
                        .foregroundStyle(Theme.Palette.textSecondary)
                        .fixedSize(horizontal: false, vertical: true)
                    if case .unreadable(let count) = status {
                        Text(settings.t("fdaUnreadable", ["count": settings.ruleCount(count)]))
                            .font(Theme.Font.caption)
                            .foregroundStyle(Theme.Palette.textSecondary)
                            .fixedSize(horizontal: false, vertical: true)
                            .accessibilityIdentifier("onboarding.fda.unreadable")
                    }
                }
                Spacer(minLength: 0)
            }
            .surfaceCard(padding: Theme.Space.m, radius: Theme.Radius.inner, tone: Theme.Palette.raised)
            .accessibilityElement(children: .combine)
            .accessibilityIdentifier("onboarding.fda.status")
            Button(settings.t("onboardingFdaOpen")) { openFullDiskAccess() }
                .buttonStyle(SecondaryButtonStyle())
                .accessibilityIdentifier("onboarding.fda.open")
        }
    }

    private var footer: some View {
        HStack(spacing: Theme.Space.m) {
            Button(settings.t("onboardingSkip")) { finish() }
                .buttonStyle(.plain)
                .font(Theme.Font.label)
                .foregroundStyle(Theme.Palette.textMuted)
                .keyboardShortcut(.cancelAction)
                .accessibilityIdentifier("onboarding.skip")
            Spacer()
            dots
            Spacer()
            Button(settings.t("onboardingBack")) { move(-1) }
                .buttonStyle(SecondaryButtonStyle())
                .disabled(page == 0)
                .accessibilityIdentifier("onboarding.back")
            if page == Self.pageCount - 1 {
                Button(settings.t("onboardingStart")) { finish() }
                    .buttonStyle(PrimaryButtonStyle())
                    .keyboardShortcut(.return, modifiers: [])
                    .accessibilityIdentifier("onboarding.start")
            } else {
                Button(settings.t("onboardingNext")) { move(1) }
                    .buttonStyle(PrimaryButtonStyle())
                    .keyboardShortcut(.return, modifiers: [])
                    .accessibilityIdentifier("onboarding.next")
            }
        }
        .padding(.horizontal, Theme.Space.xl)
        .padding(.vertical, Theme.Space.m)
    }

    private var dots: some View {
        HStack(spacing: 6) {
            ForEach(0..<Self.pageCount, id: \.self) { index in
                Circle()
                    .fill(index == page ? Theme.Palette.accent : Theme.Palette.hairline)
                    .frame(width: 7, height: 7)
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(settings.t("onboardingPage", ["n": "\(page + 1)", "total": "\(Self.pageCount)"]))
        .accessibilityIdentifier("onboarding.dots")
    }

    private func move(_ step: Int) {
        let target = min(max(page + step, 0), Self.pageCount - 1)
        guard target != page else { return }
        forward = step > 0
        page = target
    }

    private func finish() {
        settings.showingOnboarding = false
    }

    private func openFullDiskAccess() {
        let url = URL(string: FullDiskAccess.settingsURL)
            ?? URL(string: "x-apple.systempreferences:com.apple.preference.security")!
        NSWorkspace.shared.open(url)
    }
}
