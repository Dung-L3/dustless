import DustlessKit
import SwiftUI

struct SettingsView: View {
    @ObservedObject var settings: AppSettings
    @ObservedObject var login: LoginItem
    @ObservedObject var awdl: AwdlControl
    @ObservedObject var power: PowerControl
    @ObservedObject var ignores: IgnoreControl

    @State private var engineVersion: String?
    @State private var pendingPrivilege = false
    @State private var pendingPowerPrivilege = false

    @EnvironmentObject private var localized: AppSettings

    var body: some View {
        Form {
            Section {
                Picker(settings.t("language"), selection: $settings.language) {
                    ForEach(Lang.allCases) { lang in
                        Text(lang.displayName).tag(lang)
                    }
                }
                .accessibilityLabel(settings.t("language"))
                .accessibilityIdentifier("settings.language")

                Picker(settings.t("theme"), selection: $settings.appearance) {
                    ForEach(AppAppearance.allCases) { mode in
                        Text(settings.t(mode.rawValue)).tag(mode)
                    }
                }
                .pickerStyle(.segmented)
                .accessibilityLabel(settings.t("theme"))
                .help(settings.t("themeHelp"))
                .accessibilityIdentifier("settings.appearance")

                Toggle(isOn: $settings.showInDock) {
                    Text(settings.t("showInDock"))
                }
                .help(settings.t("showInDockNote"))
                .accessibilityLabel(settings.t("showInDock"))
                .accessibilityIdentifier("settings.showInDock")
            } header: {
                Text(settings.t("general"))
            } footer: {
                VStack(alignment: .leading, spacing: 2) {
                    Text(settings.t("themeNote"))
                    Text(settings.t("showInDockNote"))
                }
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            }

            Section {
                Toggle(isOn: Binding(
                    get: { login.state.isEnabled },
                    set: { login.setEnabled($0) }
                )) {
                    Text(settings.t("launchAtLogin"))
                }
                .disabled(!login.isSupported)
                .help(settings.t("launchAtLoginHelp"))
                .accessibilityLabel(settings.t("launchAtLogin"))
                .accessibilityIdentifier("settings.launchAtLogin")

                if case .unsupported(let reason) = login.state {
                    Label(settings.t(reason), systemImage: "info.circle")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }

                if case .requiresApproval = login.state {
                    Label(settings.t("loginRequiresApproval"), systemImage: "info.circle")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                        .accessibilityLabel(settings.t("loginRequiresApproval"))
                }

                if let error = login.lastError {
                    Label(settings.text(error), systemImage: "exclamationmark.triangle.fill")
                        .font(.caption)
                        .foregroundStyle(.orange)
                        .fixedSize(horizontal: false, vertical: true)
                        .accessibilityLabel(settings.t("settingsLoginError"))
                }
            } header: {
                Text(settings.t("startup"))
            } footer: {
                Text(settings.t("startupNote"))
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }

            Section {
                Picker(settings.t("settings.lowDisk.title"), selection: $settings.lowDiskThreshold) {
                    ForEach(LowDiskThreshold.allCases) { option in
                        Text(settings.t(option.titleKey)).tag(option)
                    }
                }
                .accessibilityLabel(settings.t("settings.lowDisk.title"))
                .help(settings.t("settings.lowDisk.footer"))
                .accessibilityIdentifier("settings.lowDisk")
            } header: {
                Text(settings.t("storage"))
            } footer: {
                Text(settings.t("settings.lowDisk.footer"))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }

            if power.hasBattery {
                Section {
                    Toggle(isOn: Binding(
                        get: { power.isOn },
                        set: { requestVMmode($0) }
                    )) {
                        Text(settings.t("powerVMModeTitle"))
                    }
                    .toggleStyle(.switch)
                    .tint(Theme.Palette.accent)
                    .disabled(power.busy)
                    .help(settings.t("powerVMModeDetail"))
                    .accessibilityIdentifier("settings.vmMode.toggle")

                    Text(vmStatus)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                        .accessibilityIdentifier("settings.vmMode.status")

                    if power.privilegeInstalled {
                        Label(settings.t("powerPrivilegeInstalled"), systemImage: "checkmark.seal.fill")
                            .foregroundStyle(.secondary)
                            .accessibilityIdentifier("settings.vmMode.installed")
                        Button(settings.t("powerPrivilegeRemove")) {
                            Task { await power.removePrivilege() }
                        }
                        .disabled(power.busy)
                        .accessibilityIdentifier("settings.vmMode.remove")
                    } else {
                        Button(settings.t("powerPrivilegeInstall")) {
                            pendingPowerPrivilege = true
                        }
                        .disabled(power.busy)
                        .help(settings.t("powerPrivilegeExplain"))
                        .accessibilityIdentifier("settings.vmMode.install")
                        Text(settings.t("powerPrivilegeExplain"))
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }

                    if let error = power.error {
                        Label(settings.text(error), systemImage: "exclamationmark.triangle.fill")
                            .font(.caption)
                            .foregroundStyle(.orange)
                            .fixedSize(horizontal: false, vertical: true)
                            .accessibilityIdentifier("settings.vmMode.error")
                    }
                } header: {
                    Text(settings.t("powerTitle"))
                } footer: {
                    Text(settings.t("powerVMModeNote"))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }

            Section {
                if awdl.privilegeInstalled {
                    Label(settings.t("awdlInstalled"), systemImage: "checkmark.seal.fill")
                        .foregroundStyle(.secondary)
                        .accessibilityIdentifier("settings.awdl.installed")
                    Button(settings.t("awdlRemove")) {
                        Task {
                            await awdl.removePrivilege()
                            if !awdl.privilegeInstalled {
                                AirDropPowerPolicy.shared.setAuto(false, settings: settings)
                            }
                        }
                    }
                    .disabled(awdl.busy)
                    .accessibilityIdentifier("settings.awdl.remove")
                } else {
                    Button(settings.t("awdlInstall")) { pendingPrivilege = true }
                        .disabled(awdl.busy)
                        .help(settings.t("awdlPrivilegeExplain"))
                        .accessibilityLabel(settings.t("awdlInstall"))
                        .accessibilityHint(settings.t("awdlPrivilegeExplain"))
                        .accessibilityIdentifier("settings.awdl.install")
                    Text(settings.t("awdlPrivilegeExplain"))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                        .accessibilityIdentifier("settings.awdl.explain")
                }

                if let error = awdl.error {
                    Label(settings.text(error), systemImage: "exclamationmark.triangle.fill")
                        .font(.caption)
                        .foregroundStyle(.orange)
                        .fixedSize(horizontal: false, vertical: true)
                        .accessibilityLabel(settings.t("awdlTitle"))
                }
            } header: {
                Text(settings.t("awdlTitle"))
            } footer: {
                Text(settings.t("awdlNote"))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }

            IgnoreSection(control: ignores)

            Section {
                LabeledContent(settings.t("versionLabel")) {
                    Text(appVersion)
                        .font(.subheadline.monospaced())
                }
                LabeledContent(settings.t("buildLabel")) {
                    Text(appBuild)
                        .font(.subheadline.monospaced())
                }
                LabeledContent(settings.t("engineVersionLabel")) {
                    Text(engineVersion ?? "—")
                        .font(.subheadline.monospaced())
                        .foregroundStyle(engineVersion == nil ? Color.secondary : Color.primary)
                }
                if showsMismatch {
                    Label(settings.t("engineVersionMismatch"), systemImage: "exclamationmark.triangle.fill")
                        .font(.caption)
                        .foregroundStyle(.orange)
                        .fixedSize(horizontal: false, vertical: true)
                        .accessibilityIdentifier("settings.version.mismatch")
                }
                Button(settings.t("onboardingShow")) { showOnboarding(settings) }
                    .accessibilityIdentifier("settings.onboarding.show")
            } header: {
                Text(settings.t("about"))
            }
        }
        .formStyle(.grouped)
        .task {
            await awdl.refresh()
            await power.refresh()
            await ignores.refresh()
            engineVersion = await EngineVersion.read()
        }
        .awdlPrivilegeConfirm(isPresented: $pendingPrivilege) {
            pendingPrivilege = false
            Task { await awdl.installPrivilege() }
        }
        .powerPrivilegeConfirm(isPresented: $pendingPowerPrivilege) {
            pendingPowerPrivilege = false
            Task {
                guard await power.installPrivilege() else { return }
                await power.setVMmode(true)
            }
        }
        .frame(width: 500)
        .fixedSize(horizontal: false, vertical: true)
        .tint(Theme.Palette.accent)
    }

    private var vmStatus: String {
        let source = settings.t(power.isOnBattery ? "awdlPowerBattery" : "awdlPowerAC")
        if !power.isOn { return "\(source) · \(settings.t("powerVMModeOff"))" }
        guard let battery = power.lowPowerModeBattery else {
            return "\(source) · \(settings.t("powerStatusUnknown"))"
        }
        if battery { return "\(source) · \(settings.t("powerLowPowerStillOn"))" }
        return "\(source) · \(settings.t("powerVMModeOnShort"))"
    }

    private func requestVMmode(_ on: Bool) {
        guard on else {
            Task { await power.setVMmode(false) }
            return
        }
        guard power.privilegeInstalled else {
            pendingPowerPrivilege = true
            return
        }
        Task { await power.setVMmode(true) }
    }

    private var appVersion: String {
        Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "—"
    }

    private var appBuild: String {
        Bundle.main.infoDictionary?["CFBundleVersion"] as? String ?? "—"
    }

    private var showsMismatch: Bool {
        guard let engineVersion, engineVersion != "—" else { return false }
        return engineVersion != appVersion
    }
}
