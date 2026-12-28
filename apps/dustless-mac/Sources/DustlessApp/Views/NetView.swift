import DustlessKit
import SwiftUI
import AppKit

struct NetView: View {
    @State private var pendingOp: NetOp?
    @State private var pendingPrivilege = false
    @State private var pendingAirDrop: Bool?
    @State private var pendingAuto = false
    @State private var showAdvanced = false
    @ObservedObject var net: NetControl
    @ObservedObject private var power = PowerSourceMonitor.shared
    @EnvironmentObject private var settings: AppSettings

    @State private var query = ""

    var body: some View {
        PanelScaffold {
            header
        } summary: {
            summary
        } filters: {
            filterBar
        } content: {
            operations
        }
        .confirmationDialog(
            settings.t("networkRunConfirmTitle", ["op": pendingOp.map { settings.t($0.labelKey) } ?? ""]),
            isPresented: Binding(
                get: { pendingOp != nil },
                set: { if !$0 { pendingOp = nil } }
            ),
            titleVisibility: .visible
        ) {
            Button(settings.t("networkRunConfirmAction"), role: .destructive) {
                guard let op = pendingOp else { return }
                pendingOp = nil
                Task { await net.run(op) }
            }
            .accessibilityIdentifier("network.advanced.confirm")
            Button(settings.t("confirmCancel"), role: .cancel) {
                pendingOp = nil
            }
            .accessibilityIdentifier("network.advanced.cancel")
        } message: {
            Text(confirmMessage)
        }
        .awdlPrivilegeConfirm(
            isPresented: $pendingPrivilege,
            onCancel: {
                pendingAirDrop = nil
                pendingAuto = false
            }
        ) {
            let airDrop = pendingAirDrop
            let auto = pendingAuto
            pendingAirDrop = nil
            pendingAuto = false
            pendingPrivilege = false
            Task {
                guard await net.awdl.installPrivilege() else { return }
                if let airDrop { await net.awdl.setEnabled(airDrop) }
                if auto { AirDropPowerPolicy.shared.setAuto(true, settings: settings) }
            }
        }
    }

    private var confirmMessage: String {
        guard let op = pendingOp else { return "" }
        return settings.t("networkRunConfirmBody", ["effect": settings.t(op.helpKey)])
    }

    private var header: some View {
        PanelHeader(title: settings.t("networkTitle"), identifier: "network.header") {
            HStack(spacing: PanelStyle.Space.s) {
                if net.report?.soloRoute == true {
                    StatusChip(color: .orange, text: settings.t("networkSoloRoute"))
                        .accessibilityIdentifier("network.soloRoute")
                }
                RefreshButton(
                    isBusy: net.isLoading,
                    action: { Task { await net.refresh() } },
                    identifier: "network.refresh"
                )
            }
        }
    }

    private var summary: some View {
        VStack(alignment: .leading, spacing: PanelStyle.Space.s) {
            if let error = net.loadError {
                errorLabel(error)
            }

            connection
            airDrop
        }
    }

    private var connection: some View {
        HStack(spacing: Theme.Space.m) {
            MetricTile(
                label: settings.t("networkInterface"),
                value: net.report?.iface ?? "—",
                detail: net.report?.soloRoute == true ? settings.t("networkSoloRoute") : nil,
                tone: net.report?.soloRoute == true ? .warning : .neutral,
                identifier: "network.interface"
            )
            MetricTile(
                label: settings.t("networkGateway"),
                value: net.report?.gateway ?? "—",
                identifier: "network.gateway"
            )
            MetricTile(
                label: settings.t("networkDns"),
                value: dnsServers ?? "—",
                identifier: "network.dns"
            )
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(settings.t("networkState"))
        .accessibilityIdentifier("network.connection")
    }

    private var dnsServers: String? {
        guard let dns = net.report?.dns, !dns.isEmpty else { return nil }
        return dns.joined(separator: ", ")
    }


    private var airDrop: some View {
        VStack(alignment: .leading, spacing: PanelStyle.Space.s) {
            Text(settings.t("awdlTitle"))
                .panelSectionHeader()

            VStack(alignment: .leading, spacing: PanelStyle.Space.m) {
                HStack(alignment: .top, spacing: PanelStyle.Space.m) {
                    Image(systemName: "airdrop")
                        .font(.system(size: 16))
                        .foregroundStyle(net.awdl.isOn ? Color.blue : Color.secondary)

                    VStack(alignment: .leading, spacing: 2) {
                        Text(awdlStateText)
                            .font(PanelFont.emphasis())
                            .accessibilityIdentifier("network.awdl.state")
                        Text(settings.t("awdlNote"))
                            .font(PanelFont.caption)
                            .foregroundStyle(.secondary)
                            .lineLimit(2)
                            .truncationMode(.tail)
                            .help(settings.t("awdlNote"))
                            .accessibilityLabel(settings.t("awdlNote"))
                    }

                    Spacer(minLength: PanelStyle.Space.s)

                    airDropControls
                }

                Divider()

                airDropAuto
            }
            .surfaceCard(padding: Theme.Space.m)

            if let error = net.awdl.error, error != net.loadError {
                errorLabel(error)
            }
        }
    }

    private var awdlStateText: String {
        switch net.awdl.state {
        case .on: settings.t("awdlOn")
        case .off: settings.t("awdlOff")
        default: settings.t("awdlUnknown")
        }
    }

    @ViewBuilder
    private var airDropControls: some View {
        HStack(spacing: PanelStyle.Space.s) {
            if net.awdl.privilegeInstalled {
                Image(systemName: "checkmark.seal.fill")
                    .font(.system(size: 11))
                    .foregroundStyle(.secondary)
                    .help(settings.t("awdlInstalled"))
                    .accessibilityLabel(settings.t("awdlInstalled"))
                    .accessibilityIdentifier("network.awdl.installed")
            } else {
                Button(settings.t("awdlInstall")) {
                    pendingPrivilege = true
                }
                .controlSize(.small)
                .disabled(net.awdl.busy)
                .help(settings.t("awdlPrivilegeExplain"))
                .accessibilityLabel(settings.t("awdlInstall"))
                .accessibilityHint(settings.t("awdlPrivilegeExplain"))
                .accessibilityIdentifier("network.awdl.install")
            }

            DustlessSwitch(
                isOn: Binding(
                    get: { net.awdl.isOn },
                    set: { on in requestAirDrop(on) }
                ),
                label: "AirDrop"
            )
            .disabled(net.awdl.busy || net.awdl.state == nil || net.awdl.state == .absent)
            .help(net.awdl.isOn ? settings.t("awdlTurnOff") : settings.t("awdlTurnOn"))
            .accessibilityValue(settings.t(net.awdl.isOn ? "awdlOnShort" : "awdlOffShort"))
            .accessibilityIdentifier("network.awdl.toggle")
        }
        .fixedSize(horizontal: true, vertical: false)
    }

    private var airDropAuto: some View {
        AirDropAutoRow(
            settings: settings,
            awdl: net.awdl,
            power: power,
            isBusy: net.awdl.busy,
            identifier: "network.awdl.auto"
        ) {
            pendingAirDrop = nil
            pendingAuto = true
            pendingPrivilege = true
        }
    }

    private func requestAirDrop(_ on: Bool) {
        guard !net.awdl.busy else { return }
        guard net.awdl.privilegeInstalled else {
            pendingAuto = false
            pendingAirDrop = on
            pendingPrivilege = true
            return
        }
        Task { await net.awdl.setEnabled(on) }
    }

    private var filterBar: some View {
        PanelFilterBar(
            placeholder: settings.t("networkSearchPrompt"),
            text: $query,
            filter: { EmptyView() },
            trailing: { EmptyView() },
            searchIdentifier: "network.search"
        )
    }

    private var operations: some View {
        VStack(alignment: .leading, spacing: PanelStyle.Space.s) {
            rememberRow

            runErrors

            if safeOps.isEmpty && advancedOps.isEmpty {
                NoMatchesView()
                    .frame(minHeight: 120)
            } else {
                ScrollView {
                    LazyVStack(spacing: PanelStyle.Space.s) {
                        ForEach(safeOps) { opRow($0) }
                    }
                    .padding(.bottom, PanelStyle.Space.s)
                }
                .frame(maxHeight: .infinity)
                if !advancedOps.isEmpty {
                    advancedArea
                }
            }
        }
        .safeAreaInset(edge: .bottom, spacing: 0) {
            note
        }
    }

    private var advancedArea: some View {
        DisclosureGroup(isExpanded: Binding(
            get: { showAdvanced || !query.isEmpty },
            set: { showAdvanced = $0 }
        )) {
            VStack(spacing: PanelStyle.Space.s) {
                ForEach(advancedOps) { opRow($0) }
            }
            .padding(.top, PanelStyle.Space.s)
        } label: {
            VStack(alignment: .leading, spacing: 2) {
                Text(settings.t("networkAdvancedTitle"))
                    .font(PanelFont.emphasis())
                Text(settings.t("advancedHint"))
                    .font(PanelFont.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .accessibilityIdentifier("network.advanced")
    }

    private var note: some View {
        VStack(alignment: .leading, spacing: 0) {
            Divider()
            Text(settings.t("networkNote"))
                .font(PanelFont.caption)
                .foregroundStyle(.secondary)
                .lineLimit(2)
                .truncationMode(.tail)
                .fixedSize(horizontal: false, vertical: true)
                .help(settings.t("networkNote"))
                .accessibilityLabel(settings.t("networkNote"))
                .padding(.top, PanelStyle.Space.s)
                .padding(.bottom, PanelStyle.Space.xs)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .background(.ultraThinMaterial)
    }

    @ViewBuilder
    private var runErrors: some View {
        if let error = net.runError {
            errorLabel(error) { net.dismissRunError() }
        }

        if let error = net.privilegeError, error != net.loadError {
            errorLabel(error) { net.dismissPrivilegeError() }
        }
    }

    @ViewBuilder
    private var rememberRow: some View {
        HStack(spacing: PanelStyle.Space.s) {
            if net.privilegeInstalled {
                Label(settings.t("netRemembered"), systemImage: "checkmark.seal")
                    .font(PanelFont.secondary)
                    .foregroundStyle(.secondary)
                    .help(settings.t("netRememberExplain"))
                    .accessibilityLabel(settings.t("netRemembered"))
                    .accessibilityIdentifier("network.remembered")
                Spacer(minLength: PanelStyle.Space.s)
                Button(settings.t("netForget")) {
                    Task { await net.removePrivilege() }
                }
                .controlSize(.small)
                .disabled(net.privilegeBusy)
                .help(settings.t("netForget"))
                .accessibilityLabel(settings.t("netForget"))
                .accessibilityIdentifier("network.forget")
            } else {
                Button(settings.t("netRemember")) {
                    Task { await net.installPrivilege() }
                }
                .controlSize(.small)
                .disabled(net.privilegeBusy)
                .help(settings.t("netRememberExplain"))
                .accessibilityLabel(settings.t("netRemember"))
                .accessibilityHint(settings.t("netRememberExplain"))
                .accessibilityIdentifier("network.remember")
                Text(settings.t("netRememberExplain"))
                    .font(PanelFont.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 0)
            }
        }
        .padding(.horizontal, PanelStyle.Space.s)
    }

    private func opRow(_ op: NetOp) -> some View {
        let outcome = net.outcome(for: op)
        return VStack(alignment: .leading, spacing: 5) {
            HStack(spacing: PanelStyle.Space.s) {
                Image(systemName: op.symbol)
                    .font(.system(size: 13))
                    .foregroundStyle(.secondary)
                    .frame(width: 18)

                VStack(alignment: .leading, spacing: 2) {
                    Text(settings.t(op.labelKey))
                        .font(PanelFont.emphasis(.semibold))
                    Text(settings.t(op.helpKey))
                        .font(PanelFont.caption)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }

                Spacer(minLength: PanelStyle.Space.s)

                if op.isAdvanced {
                    StatusChip(color: .orange, text: settings.t("networkNeedsAdmin"))
                }

                if let outcome {
                    statusGlyph(outcome, op: op)
                }

                runButton(op)
            }

            if let outcome, !outcome.detail.isEmpty {
                Text(outcome.detail)
                    .font(PanelFont.mono(10.5))
                    .foregroundStyle(outcome.needsAttention ? Color.orange : Color.secondary)
                    .textSelection(.enabled)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.leading, 26)
            }
        }
        .padding(.horizontal, PanelStyle.Space.m)
        .padding(.vertical, PanelStyle.Space.s)
        .panelCard(PanelStyle.rowFill)
        .accessibilityElement(children: .contain)
    }

    @ViewBuilder
    private func runButton(_ op: NetOp) -> some View {
        let running = net.isRunning(op)
        Button {
            pendingOp = op
        } label: {
            if running {
                HStack(spacing: 5) {
                    ProgressView()
                        .controlSize(.small)
                        .scaleEffect(0.7)
                        .frame(width: 11, height: 11)
                    Text(settings.t("networkRunning"))
                }
            } else {
                Text(settings.t("networkRun"))
            }
        }
        .controlSize(.small)
        .disabled(running || net.isBusy || net.privilegeBusy)
        .help(settings.t(op.helpKey))
        .accessibilityLabel(settings.t("networkRunNamed", ["name": settings.t(op.labelKey)]))
        .accessibilityHint(op.isAdvanced ? settings.t("networkNote") : settings.t(op.helpKey))
        .accessibilityIdentifier("network.run.\(op.id)")
    }

    @ViewBuilder
    private func statusGlyph(_ outcome: NetOutcome, op: NetOp) -> some View {
        let (symbol, tint) = Self.outcomeAppearance(outcome.status)
        Image(systemName: symbol)
            .font(.system(size: 12, weight: .medium))
            .foregroundStyle(tint)
            .help(outcome.detail)
            .accessibilityLabel(outcome.detail)
            .accessibilityIdentifier("network.outcome.\(op.id)")
    }

    private static func outcomeAppearance(_ status: NetOutcomeStatus) -> (symbol: String, tint: Color) {
        switch status {
        case .ran: ("checkmark.circle.fill", .green)
        case .refused: ("hand.raised.fill", .orange)
        case .failed: ("xmark.octagon.fill", .red)
        case .skipped, .notApplicable: ("minus.circle", .secondary)
        }
    }

    private var safeOps: [NetOp] {
        filteredOps.filter { !$0.isAdvanced }
    }

    private var advancedOps: [NetOp] {
        filteredOps.filter { $0.isAdvanced }
    }

    private var filteredOps: [NetOp] {
        let needle = query.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        return NetOp.allCases.filter { op in
            needle.isEmpty || matches(needle, op)
        }
    }

    private func matches(_ needle: String, _ op: NetOp) -> Bool {
        settings.t(op.labelKey).lowercased().contains(needle) || op.id.contains(needle)
    }

    private func errorLabel(_ error: L10nText, onDismiss: (() -> Void)? = nil) -> some View {
        HStack(alignment: .top, spacing: PanelStyle.Space.s) {
            EngineErrorMessage(text: error)
            if let onDismiss {
                Button(action: onDismiss) {
                    Image(systemName: "xmark")
                        .font(.system(size: 9, weight: .bold))
                }
                .buttonStyle(.plain)
                .foregroundStyle(.secondary)
                .help(settings.t("close"))
                .accessibilityLabel(settings.t("close"))
                .accessibilityIdentifier("network.error.dismiss")
            }
        }
    }
}
