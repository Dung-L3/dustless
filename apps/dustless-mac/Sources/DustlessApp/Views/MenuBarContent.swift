import AppKit
import Combine
import DustlessKit
import SwiftUI

@MainActor
private final class ModuleDismissGate {
    static let shared = ModuleDismissGate()
    var module: Module?
}

struct MenuBarContent: View {
    @ObservedObject var store: ScanStore
    @ObservedObject var router: AppRouter
    @ObservedObject var net: NetControl
    @ObservedObject var awdl: AwdlControl
    @ObservedObject var power: PowerControl
    let onOpenWindow: () -> Void

    @EnvironmentObject private var settings: AppSettings
    @Environment(\.openSettings) private var openSettings
    @Environment(\.dismiss) private var dismiss
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    @State private var pendingPrivilege = false
    @State private var pendingAirDrop: Bool?
    @State private var pendingPower = false

    var body: some View {
        VStack(alignment: .leading, spacing: PanelStyle.Space.m) {
            header
            MenuBarStatusCard(store: store, net: net)
            actions
            Divider()
            destinations
            Divider()
            airDrop
            if power.hasBattery {
                Divider()
                vmMode
            }
            Divider()
            footer
        }
        .padding(PanelStyle.Space.m)
        .frame(width: Theme.Size.popover)
        .onChange(of: router.module) { _, module in
            if ModuleDismissGate.shared.module == module {
                ModuleDismissGate.shared.module = nil
                return
            }
            ModuleDismissGate.shared.module = nil
            dismiss()
        }
        .task { await refreshLive() }
        .awdlPrivilegeConfirm(
            isPresented: $pendingPrivilege,
            onCancel: { pendingAirDrop = nil }
        ) {
            let on = pendingAirDrop ?? !awdl.isOn
            pendingAirDrop = nil
            pendingPrivilege = false
            Task {
                guard await awdl.installPrivilege() else { return }
                await awdl.setEnabled(on)
            }
        }
        .powerPrivilegeConfirm(isPresented: $pendingPower) {
            pendingPower = false
            Task {
                guard await power.installPrivilege() else { return }
                await power.setVMmode(true)
            }
        }
        .onReceive(NotificationCenter.default.publisher(for: NSWindow.didBecomeKeyNotification)) { note in
            guard let window = note.object as? NSWindow,
                  window !== MainWindowTracker.shared.window else { return }
            Task { await refreshLive() }
        }
    }

    private var header: some View {
        let provenance = settings.provenance(store.report, scannedAt: store.scannedAt, engineFailed: store.engineError != nil)
        return VStack(alignment: .leading, spacing: PanelStyle.Space.xs) {
            HStack(spacing: PanelStyle.Space.s) {
                if let mark = MenuBarIcon.image {
                    Image(nsImage: mark)
                        .resizable()
                        .frame(width: 14, height: 14)
                }
                Text("Dustless")
                    .font(PanelFont.emphasis(.semibold))
                Spacer(minLength: PanelStyle.Space.s)
                refreshButton
            }

            Text(provenance)
                .font(PanelFont.caption)
                .foregroundStyle(.secondary)
                .lineLimit(1)
                .truncationMode(.middle)
                .help(provenance)
                .accessibilityIdentifier("menubar.provenance")

            failure

            if let report = store.report {
                UnscannableNotice(report: report, compact: true, identifier: "menubar.unscannable")
            }
        }
    }

    @ViewBuilder
    private var failure: some View {
        if let error = store.engineError {
            VStack(alignment: .leading, spacing: 2) {
                Label(
                    settings.t(store.report == nil ? "engineUnavailable" : "menuStale"),
                    systemImage: "exclamationmark.triangle.fill"
                )
                .font(PanelFont.caption)
                .foregroundStyle(.orange)

                EngineErrorMessage(text: error, showsPaths: false)
                    .fixedSize(horizontal: false, vertical: true)
                    .help(settings.text(error))
            }
            .accessibilityIdentifier("menubar.failure")
        }
    }

    private var refreshButton: some View {
        Button {
            Task { await refreshLive() }
        } label: {
            Image(systemName: "arrow.clockwise")
                .font(.system(size: 11, weight: .medium))
                .frame(width: 22, height: 22)
                .contentShape(Rectangle())
        }
        .buttonStyle(.borderless)
        .help(settings.t("refreshHelp"))
        .accessibilityLabel(settings.t("refresh"))
        .accessibilityIdentifier("menubar.refresh")
    }

    private func leave(after delay: TimeInterval = 0, _ action: @escaping @MainActor () -> Void) {
        dismiss()
        if delay > 0 {
            Task { @MainActor in
                try? await Task.sleep(nanoseconds: UInt64(delay * 1_000_000_000))
                action()
            }
        } else {
            action()
        }
    }

    private func prepareDismiss(for module: Module) {
        if router.module != module {
            ModuleDismissGate.shared.module = module
        }
    }

    private var actions: some View {
        VStack(spacing: PanelStyle.Space.s) {
            if let apply = store.lastApply, !store.isBusy, store.selectedFindings.isEmpty {
                Label(
                    settings.t("menubar.result", [
                        "deleted": ByteFormat.string(apply.deletedBytes),
                        "freed": ByteFormat.string(apply.volumeDelta),
                    ]),
                    systemImage: "checkmark.circle.fill"
                )
                .font(PanelFont.caption)
                .foregroundStyle(.secondary)
                .imageScale(.small)
                .lineLimit(1)
                .truncationMode(.tail)
                .frame(maxWidth: .infinity, alignment: .leading)
                .transition(.opacity)
                .help(settings.t("menubar.resultHelp"))
                .accessibilityIdentifier("menubar.result")
            }

            if !store.selectedFindings.isEmpty {
                Text(settings.t("selectedLine", [
                    "count": settings.itemCount(store.selectedFindings.count),
                    "size": ByteFormat.string(store.selectedBytes),
                ]))
                .font(PanelFont.caption)
                .foregroundStyle(.secondary)
                .frame(maxWidth: .infinity, alignment: .leading)
                .transition(.opacity)
            }

            if store.isBusy {
                busyStrip
            } else {
                HStack(spacing: PanelStyle.Space.s) {
                    primaryButton
                    if store.report != nil {
                        rescanRow
                    }
                }
            }
        }
        .animation(PanelMotion.gated(reduceMotion, PanelMotion.fade), value: store.selectedFindings.isEmpty)
        .animation(PanelMotion.gated(reduceMotion, PanelMotion.crossfade), value: store.report == nil)
        .animation(PanelMotion.gated(reduceMotion, PanelMotion.fade), value: store.isBusy)
    }

    private var busyStrip: some View {
        HStack(spacing: PanelStyle.Space.s) {
            ScanActivityIcon(active: true, size: 13)
            Text(busyText)
                .font(PanelFont.caption)
                .foregroundStyle(.secondary)
                .lineLimit(2)
                .fixedSize(horizontal: false, vertical: true)
                .truncationMode(.tail)
                .help(busyText)
            Spacer(minLength: 0)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("menubar.busy")
    }

    private var busyText: String {
        if store.scanPermission == .waiting { return settings.t("scanPermissionShort") }
        return store.busyMessage.map { settings.text($0) } ?? settings.t("scanningShort")
    }

    @ViewBuilder
    private var primaryButton: some View {
        if store.report == nil {
            Button {
                Task { await store.rescan() }
            } label: {
                Text(scanLabel).frame(maxWidth: .infinity)
            }
            .buttonStyle(WidePrimaryButtonStyle())
            .help(settings.t("rescanHelp"))
            .transition(.opacity)
            .accessibilityIdentifier("menubar.scan")
        } else if !store.selectedFindings.isEmpty {
            Button(action: reviewAndClean) {
                Text(settings.t("reviewAndDelete"))
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(WidePrimaryButtonStyle())
            .disabled(!store.canClean)
            .help(settings.t("reviewAndDeleteHelp"))
            .accessibilityLabel(settings.t("overviewReview", [
                "count": settings.itemCount(store.selectedFindings.count),
                "size": ByteFormat.string(store.selectedBytes),
            ]))
            .transition(.opacity)
            .accessibilityIdentifier("menubar.review")
        } else if !store.safeCleanFindings.isEmpty {
            Button(action: quickClean) {
                Text(settings.t("menubar.cleanSafely", [
                    "items": settings.itemCount(store.safeCleanFindings.count),
                    "size": ByteFormat.string(store.safeCleanBytes),
                ]))
                .frame(maxWidth: .infinity)
            }
            .buttonStyle(WidePrimaryButtonStyle())
            .disabled(store.isBusy || store.phase != .ready)
            .help(settings.t("menubar.cleanSafelyHelp"))
            .accessibilityHint(settings.t("menubar.cleanSafelyHelp"))
            .transition(.opacity)
            .accessibilityIdentifier("menubar.quickClean")
        } else {
            Button {
                prepareDismiss(for: .cleanup)
                leave {
                    onOpenWindow()
                    router.select(.cleanup)
                }
            } label: {
                Text(settings.t("menuPickToClean")).frame(maxWidth: .infinity)
            }
            .buttonStyle(WidePrimaryButtonStyle())
            .help(settings.t("menuPickToClean"))
            .transition(.opacity)
            .accessibilityIdentifier("menubar.pick")
        }
    }

    private var rescanRow: some View {
        Button {
            Task { await store.rescan() }
        } label: {
            Image(systemName: "arrow.clockwise")
                .font(.system(size: 12, weight: .semibold))
                .foregroundStyle(Theme.Palette.textPrimary)
                .frame(width: 34, height: 34)
                .background(Theme.Palette.raised, in: .circle)
                .overlay { Circle().stroke(Theme.Palette.hairline, lineWidth: 1) }
                .contentShape(.circle)
        }
        .buttonStyle(.plain)
        .disabled(store.isBusy)
        .help(settings.t("rescanHelp"))
        .accessibilityLabel(settings.t("rescan"))
        .accessibilityIdentifier("menubar.rescan")
    }

    private var scanLabel: String {
        if store.isBusy { return settings.t("scanningShort") }
        return store.report == nil ? settings.t("scanNow") : settings.t("rescan")
    }

    private func reviewAndClean() {
        prepareDismiss(for: .cleanup)
        leave(after: 0.25) {
            onOpenWindow()
            router.select(.cleanup)
            presentConfirmation()
        }
    }

    private func quickClean() {
        prepareDismiss(for: .cleanup)
        leave(after: 0.25) {
            onOpenWindow()
            store.tierTab = .safe
            store.selectQuickClean()
            router.select(.cleanup)
            presentConfirmation()
        }
    }

    private func presentConfirmation() {
        onOpenWindow()
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) {
            store.showingConfirmation = true
        }
    }

    private var destinations: some View {
        LazyVGrid(
            columns: Array(repeating: GridItem(.flexible(), spacing: PanelStyle.Space.xs), count: 3),
            spacing: PanelStyle.Space.xs
        ) {
            ForEach(Module.allCases) { module in
                ModuleTile(
                    title: settings.t(module.titleKey),
                    symbol: module.symbolName,
                    shortcut: keyEquivalent(module),
                    badge: module == .cleanup && !store.selectedFindings.isEmpty ? "\(store.selectedFindings.count)" : nil,
                    identifier: "menubar.module.\(module.rawValue)"
                ) {
                    prepareDismiss(for: module)
                    leave {
                        onOpenWindow()
                        router.select(module)
                    }
                }
            }
        }
    }

    private func keyEquivalent(_ module: Module) -> String {
        let mods = module.shortcut.modifiers
        var glyphs = ""
        if mods.contains(.control) { glyphs += "\u{2303}" }
        if mods.contains(.option) { glyphs += "\u{2325}" }
        if mods.contains(.shift) { glyphs += "\u{21E7}" }
        if mods.contains(.command) { glyphs += "\u{2318}" }
        return glyphs + String(module.shortcut.key.character).uppercased()
    }

    private var airDrop: some View {
        MenuBarAirDropRow(settings: settings, awdl: awdl) { on in
            pendingAirDrop = on
            pendingPrivilege = true
        }
    }

    private var vmMode: some View {
        VMModeRow(settings: settings, power: power) {
            pendingPower = true
        }
    }

    private var footer: some View {
        HStack(spacing: PanelStyle.Space.s) {
            Button {
                leave { onOpenWindow() }
            } label: {
                Text(settings.t("openDustless"))
            }
            .controlSize(.small)
            .accessibilityIdentifier("menubar.open")

            Spacer(minLength: PanelStyle.Space.s)

            Button {
                leave { openSettings() }
            } label: {
                Image(systemName: "gearshape")
                    .frame(width: 22, height: 22)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.borderless)
            .help(settings.t("settingsOpen"))
            .accessibilityLabel(settings.t("settingsOpen"))
            .accessibilityIdentifier("menubar.settings")

            Button {
                NSApp.terminate(nil)
            } label: {
                Image(systemName: "power")
                    .frame(width: 22, height: 22)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.borderless)
            .help(settings.t("quitDustless"))
            .accessibilityLabel(settings.t("quitDustless"))
            .accessibilityIdentifier("menubar.quit")
        }
    }

    private func refreshLive() async {
        await store.ensureMemory()
        await net.refreshIfStale()
        await store.fetchStorage()
    }
}
private struct ModuleTile: View {
    let title: String
    let symbol: String
    let shortcut: String
    let badge: String?
    let identifier: String
    let action: () -> Void

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var hovered = false

    var body: some View {
        Button(action: action) {
            VStack(spacing: 4) {
                Image(systemName: symbol)
                    .font(.system(size: 15, weight: .medium))
                    .foregroundStyle(hovered ? Theme.Palette.accent : Theme.Palette.textSecondary)
                    .symbolEffect(.bounce, value: reduceMotion ? false : hovered)
                    .frame(height: 18)
                Text(title)
                    .font(PanelFont.caption)
                    .foregroundStyle(Theme.Palette.textPrimary)
                    .lineLimit(1)
                    .minimumScaleFactor(0.8)
            }
            .frame(maxWidth: .infinity)
            .padding(.vertical, PanelStyle.Space.s)
            .background(Theme.Palette.hover.opacity(hovered ? 1 : 0.55), in: .rect(cornerRadius: Theme.Radius.control))
            .overlay { RoundedRectangle(cornerRadius: Theme.Radius.control).stroke(Theme.Palette.hairline, lineWidth: 1) }
            .overlay(alignment: .topTrailing) {
                if let badge {
                    Text(badge)
                        .font(Theme.Font.number(.semibold, size: 9))
                        .foregroundStyle(Theme.Palette.onAccent)
                        .padding(.horizontal, 5)
                        .padding(.vertical, 1)
                        .background(Theme.Palette.accent, in: .capsule)
                        .padding(4)
                        .transition(.scale.combined(with: .opacity))
                }
            }
            .scaleEffect(hovered && !reduceMotion ? 1.03 : 1)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .animation(Motion.gated(reduceMotion, Motion.control), value: hovered)
        .onHover { hovered = $0 }
        .help("\(title) (\(shortcut))")
        .accessibilityLabel(title)
        .accessibilityIdentifier(identifier)
    }
}
