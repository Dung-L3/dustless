import AppKit
import DustlessKit
import SwiftUI

enum AppAppearance: String, CaseIterable, Identifiable {
    case system
    case light
    case dark

    var id: String { rawValue }

    @MainActor
    var nsAppearance: NSAppearance? {
        switch self {
        case .system: nil
        case .light: NSAppearance(named: .aqua)
        case .dark: NSAppearance(named: .darkAqua)
        }
    }
}

@MainActor
final class AppSettings: ObservableObject {
    private enum Key {
        static let language = "dustless.language"
        static let appearance = "dustless.appearance"
        static let showInDock = "dustless.showInDock"
        static let autoAirDropOnBattery = "dustless.autoAirDropOnBattery"
        static let onboardingDone = "dustless.onboardingDone"
        static let lowDiskGB = "dustless.lowDiskGB"
    }

    private let store = SettingsStore()

    @Published var language: Lang {
        didSet { store.set(language.rawValue, forKey: Key.language) }
    }

    @Published var appearance: AppAppearance {
        didSet {
            store.set(appearance.rawValue, forKey: Key.appearance)
            applyAppearance()
        }
    }

    @Published var showInDock: Bool {
        didSet {
            store.set(showInDock, forKey: Key.showInDock)
            applyActivationPolicy()
        }
    }

    @Published var autoAirDropOnBattery: Bool {
        didSet { store.set(autoAirDropOnBattery, forKey: Key.autoAirDropOnBattery) }
    }

    @Published var showingOnboarding: Bool {
        didSet {
            if !showingOnboarding { store.set(true, forKey: Key.onboardingDone) }
        }
    }

    @Published var lowDiskThreshold: LowDiskThreshold {
        didSet { store.set(lowDiskThreshold.rawValue, forKey: Key.lowDiskGB) }
    }

    init() {
        let stored = store.string(Key.language)
        language = stored.flatMap(Lang.init(rawValue:))
            ?? Lang.preferred(Locale.preferredLanguages.first ?? "en")
        let storedAppearance = store.string(Key.appearance)
        appearance = storedAppearance.flatMap(AppAppearance.init(rawValue:)) ?? .system
        showInDock = store.object(Key.showInDock) as? Bool ?? true
        autoAirDropOnBattery = store.object(Key.autoAirDropOnBattery) as? Bool ?? false
        showingOnboarding = !(store.object(Key.onboardingDone) as? Bool ?? false)
        lowDiskThreshold = (store.object(Key.lowDiskGB) as? Int).flatMap(LowDiskThreshold.init(rawValue:))
            ?? LowDiskThreshold.standard
        applyAppearance()
        applyActivationPolicy()
        trackMainWindow()
    }

    func applyAppearance() {
        NSApplication.shared.appearance = appearance.nsAppearance
    }

    private var mainWindowOpen = true
    private var windowObservers: [NSObjectProtocol] = []

    nonisolated static func activationPolicy(showInDock: Bool, mainWindowOpen: Bool) -> NSApplication.ActivationPolicy {
        showInDock && mainWindowOpen ? .regular : .accessory
    }

    func applyActivationPolicy() {
        NSApplication.shared.setActivationPolicy(Self.activationPolicy(showInDock: showInDock, mainWindowOpen: mainWindowOpen))
    }

    func mainWindowChanged(open: Bool) {
        guard open != mainWindowOpen else { return }
        mainWindowOpen = open
        applyActivationPolicy()
        if open { NSApp.activate(ignoringOtherApps: true) }
    }

    private static func isMainWindow(_ window: NSWindow) -> Bool {
        !(window is NSPanel) && window.title == "Dustless"
    }

    private func trackMainWindow() {
        let center = NotificationCenter.default
        let watch: (Notification.Name, Bool) -> NSObjectProtocol = { name, open in
            center.addObserver(forName: name, object: nil, queue: nil) { [weak self] note in
                let window = note.object as? NSWindow
                MainActor.assumeIsolated {
                    guard let window, Self.isMainWindow(window) else { return }
                    let others = NSApp.windows.contains { $0 !== window && $0.isVisible && Self.isMainWindow($0) }
                    self?.mainWindowChanged(open: open || others)
                }
            }
        }
        windowObservers = [
            watch(NSWindow.willCloseNotification, false),
            watch(NSWindow.didBecomeKeyNotification, true),
        ]
    }

    func t(_ key: String, _ vars: [String: String] = [:]) -> String {
        L10n.render(language, key, vars)
    }

    func count(_ n: Int, _ one: String, _ many: String) -> String {
        n == 1 ? t(one) : t(many, ["n": "\(n)"])
    }

    func itemCount(_ n: Int) -> String { count(n, "itemOne", "itemMany") }
    func pathCount(_ n: Int) -> String { count(n, "countPathOne", "countPathMany") }
    func fileCount(_ n: Int) -> String { count(n, "countFileOne", "countFileMany") }
    func appCount(_ n: Int) -> String { count(n, "countAppOne", "countAppMany") }
    func processCount(_ n: Int) -> String { count(n, "countProcessOne", "countProcessMany") }
    func ruleCount(_ n: Int) -> String { count(n, "countRuleOne", "countRuleMany") }
    func lockedCount(_ n: Int) -> String { count(n, "countLockedOne", "countLockedMany") }
    func relatedCount(_ n: Int) -> String { count(n, "countRelatedOne", "countRelatedMany") }

    func text(_ text: L10nText?) -> String {
        text.map { L10n.text(language, $0) } ?? ""
    }

    func tierLabel(_ tier: Tier) -> String {
        L10n.render(language, L10n.tierKey(tier))
    }

    func tierExplanation(_ tier: Tier) -> String {
        L10n.render(language, "\(L10n.tierKey(tier))Hint")
    }

    func tabTitle(_ tab: TierTab) -> String {
        L10n.render(language, tab.titleKey)
    }

    func tabEmpty(_ tab: TierTab) -> String {
        L10n.render(language, tab.emptyKey)
    }

    func relativeAge(since date: Date?) -> String {
        guard let date else { return t("overviewAgeNow") }
        let seconds = Date().timeIntervalSince(date)
        if seconds < 60 { return t("overviewAgeNow") }
        if seconds < 3600 { return t("overviewAgeMinutes", ["n": "\(Int(seconds / 60))"]) }
        if seconds < 86400 { return t("overviewAgeHours", ["n": "\(Int(seconds / 3600))"]) }
        return t("overviewAgeDays", ["n": "\(Int(seconds / 86400))"])
    }

    func provenance(_ report: ScanReport?, scannedAt: Date?, engineFailed: Bool) -> String {
        guard let report else {
            return engineFailed ? t("engineUnavailable") : t("overviewNoScan")
        }
        return t("overviewProvenance", [
            "age": relativeAge(since: scannedAt),
            "rules": "\(Set(report.findings.map(\.ruleId)).count)",
            "ms": Duration.milliseconds(report.scannedMs),
        ])
    }

    func pressureLabel(_ pressure: Pressure) -> String {
        switch pressure {
        case .normal: t("pressureNormal")
        case .warn: t("pressureWarn")
        case .critical: t("pressureCritical")
        }
    }

    func age(_ days: Double) -> String {
        days < 1 ? t("today") : t("ageDays", ["n": "\(Int(days.rounded()))"])
    }
}