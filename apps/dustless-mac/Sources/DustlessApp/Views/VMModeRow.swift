import DustlessKit
import SwiftUI

struct VMModeRow: View {
    @ObservedObject var settings: AppSettings
    @ObservedObject var power: PowerControl
    let onNeedsPrivilege: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: PanelStyle.Space.xs) {
            HStack(spacing: PanelStyle.Space.s) {
                Image(systemName: "desktopcomputer")
                    .font(.system(size: 12))
                    .foregroundStyle(power.isOn ? Theme.Palette.accent : Color.secondary)
                    .frame(width: 18)
                Text(settings.t("powerVMModeTitle"))
                    .font(PanelFont.emphasis())
                    .lineLimit(1)
                Spacer(minLength: PanelStyle.Space.s)
                DustlessSwitch(
                    isOn: Binding(
                        get: { power.isOn },
                        set: { on in request(on) }
                    ),
                    label: settings.t("powerVMModeTitle")
                )
                .disabled(power.busy)
                .help(settings.t("powerVMModeDetail"))
                .accessibilityValue(settings.t(power.isOn ? "powerOnShort" : "powerOffShort"))
                .accessibilityIdentifier("menubar.vmMode.toggle")
            }
            .help(settings.t("powerVMModeDetail"))

            Text(status)
                .font(PanelFont.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
                .help(settings.t("powerVMModeDetail"))
                .accessibilityIdentifier("menubar.vmMode.status")

            if let error = power.error {
                Label(settings.text(error), systemImage: "exclamationmark.triangle.fill")
                    .font(PanelFont.caption)
                    .foregroundStyle(.orange)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("menubar.vmMode.error")
            }
        }
    }

    private var status: String {
        if !power.privilegeInstalled { return settings.t("powerNeedsPrivilege") }
        if !power.isOn { return settings.t("powerVMModeOff") }
        guard let battery = power.lowPowerModeBattery else { return settings.t("powerStatusUnknown") }
        return battery ? settings.t("powerLowPowerStillOn") : settings.t("powerVMModeOnShort")
    }

    private func request(_ on: Bool) {
        guard on else {
            Task { await power.setVMmode(false) }
            return
        }
        guard power.privilegeInstalled else {
            onNeedsPrivilege()
            return
        }
        Task { await power.setVMmode(true) }
    }
}
