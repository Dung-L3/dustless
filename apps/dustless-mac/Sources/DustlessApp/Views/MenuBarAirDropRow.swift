import DustlessKit
import SwiftUI

struct MenuBarAirDropRow: View {
    @ObservedObject var settings: AppSettings
    @ObservedObject var awdl: AwdlControl
    let onNeedsPrivilege: (Bool) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: PanelStyle.Space.s) {
            HStack(spacing: PanelStyle.Space.s) {
                Image(systemName: "airdrop")
                    .font(.system(size: 12))
                    .foregroundStyle(awdl.isOn ? Color.blue : Color.secondary)
                    .frame(width: 18)
                Text(airDropState)
                    .font(PanelFont.emphasis())
                    .lineLimit(1)
                Spacer(minLength: PanelStyle.Space.s)
                airDropSwitch
            }
            .help(airDropHelp)

            if settings.autoAirDropOnBattery {
                Text(settings.t("awdlAutoShort"))
                    .font(PanelFont.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                    .help(settings.t("awdlAutoDetail"))
                    .accessibilityIdentifier("menubar.awdl.auto")
            }

            if let error = awdl.error {
                EngineErrorMessage(text: error, showsPaths: false)
                    .fixedSize(horizontal: false, vertical: true)
                    .help(settings.text(error))
            }
        }
    }

    private var airDropState: String {
        switch awdl.state {
        case .on: settings.t("awdlOnShort")
        case .off: settings.t("awdlOffShort")
        default: settings.t("awdlUnknown")
        }
    }

    private var airDropHelp: String {
        switch awdl.state {
        case .on: settings.t("awdlOn")
        case .off: settings.t("awdlOff")
        default: settings.t("awdlUnknown")
        }
    }

    @ViewBuilder
    private var airDropSwitch: some View {
        if let state = awdl.state, state != .absent {
            DustlessSwitch(
                isOn: Binding(
                    get: { awdl.isOn },
                    set: { on in requestAirDrop(on) }
                ),
                label: "AirDrop"
            )
            .disabled(awdl.busy)
            .help(airDropHelp)
            .accessibilityValue(settings.t(awdl.isOn ? "awdlOnShort" : "awdlOffShort"))
            .accessibilityIdentifier("menubar.awdl.toggle")
        }
    }

    private func requestAirDrop(_ on: Bool) {
        guard !awdl.busy else { return }
        guard awdl.privilegeInstalled else {
            onNeedsPrivilege(on)
            return
        }
        Task { await awdl.setEnabled(on) }
    }
}
