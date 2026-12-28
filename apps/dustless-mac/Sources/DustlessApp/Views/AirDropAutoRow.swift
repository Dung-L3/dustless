import SwiftUI

struct AirDropAutoRow: View {
    @ObservedObject var settings: AppSettings
    @ObservedObject var awdl: AwdlControl
    @ObservedObject var power: PowerSourceMonitor
    let isBusy: Bool
    let identifier: String
    let onNeedsPermission: () -> Void

    var body: some View {
        if power.hasBattery {
            VStack(alignment: .leading, spacing: PanelStyle.Space.xs) {
                Toggle(isOn: Binding(
                    get: { settings.autoAirDropOnBattery },
                    set: { on in request(on) }
                )) {
                    label
                }
                .toggleStyle(DustlessSwitchStyle())
                .disabled(isBusy || awdl.state == nil || awdl.state == .absent)
                .help(settings.t("awdlAutoDetail"))
                .accessibilityLabel(settings.t("awdlAutoTitle"))
                .accessibilityHint(settings.t("awdlAutoDetail"))
                .accessibilityIdentifier(identifier)

                if settings.autoAirDropOnBattery && !awdl.privilegeInstalled {
                    Label(settings.t("awdlAutoNeedsPrivilege"), systemImage: "exclamationmark.triangle.fill")
                        .font(PanelFont.caption)
                        .foregroundStyle(.orange)
                        .fixedSize(horizontal: false, vertical: true)
                        .accessibilityIdentifier("\(identifier).permission")
                }
            }
        }
    }

    private var label: some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack(spacing: PanelStyle.Space.xs) {
                Text(settings.t("awdlAutoTitle"))
                    .font(PanelFont.emphasis())
                if settings.autoAirDropOnBattery {
                    Text("·")
                        .font(PanelFont.caption)
                        .foregroundStyle(.secondary)
                    Text(settings.t(power.isOnBattery ? "awdlPowerBattery" : "awdlPowerAC"))
                        .font(PanelFont.caption)
                        .foregroundStyle(.secondary)
                }
            }
            Text(settings.t("awdlAutoDetail"))
                .font(PanelFont.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    private func request(_ on: Bool) {
        guard on else {
            AirDropPowerPolicy.shared.setAuto(false, settings: settings)
            return
        }
        guard awdl.privilegeInstalled else {
            onNeedsPermission()
            return
        }
        AirDropPowerPolicy.shared.setAuto(true, settings: settings)
    }
}
