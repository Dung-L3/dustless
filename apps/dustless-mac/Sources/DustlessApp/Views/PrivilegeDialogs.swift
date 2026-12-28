import DustlessKit
import SwiftUI

struct AwdlPrivilegeConfirm: ViewModifier {
    @Binding var isPresented: Bool
    var onCancel: () -> Void = {}
    let onConfirm: () -> Void

    @EnvironmentObject private var settings: AppSettings

    func body(content: Content) -> some View {
        content.confirmationDialog(
            settings.t("awdlInstall"),
            isPresented: $isPresented,
            titleVisibility: .visible
        ) {
            Button(settings.t("awdlInstallAction"), action: onConfirm)
            Button(settings.t("confirmCancel"), role: .cancel) {
                isPresented = false
                onCancel()
            }
        } message: {
            Text(settings.t("awdlPrivilegeExplain"))
        }
    }
}

extension View {
    func awdlPrivilegeConfirm(
        isPresented: Binding<Bool>,
        onCancel: @escaping () -> Void = {},
        onConfirm: @escaping () -> Void
    ) -> some View {
        modifier(AwdlPrivilegeConfirm(isPresented: isPresented, onCancel: onCancel, onConfirm: onConfirm))
    }
}

struct PowerPrivilegeConfirm: ViewModifier {
    @Binding var isPresented: Bool
    var onCancel: () -> Void = {}
    let onConfirm: () -> Void

    @EnvironmentObject private var settings: AppSettings

    func body(content: Content) -> some View {
        content.confirmationDialog(
            settings.t("powerPrivilegeTitle"),
            isPresented: $isPresented,
            titleVisibility: .visible
        ) {
            Button(settings.t("powerPrivilegeInstallAction"), action: onConfirm)
            Button(settings.t("confirmCancel"), role: .cancel) {
                isPresented = false
                onCancel()
            }
        } message: {
            Text(settings.t("powerPrivilegeExplain"))
        }
    }
}

extension View {
    func powerPrivilegeConfirm(
        isPresented: Binding<Bool>,
        onCancel: @escaping () -> Void = {},
        onConfirm: @escaping () -> Void
    ) -> some View {
        modifier(PowerPrivilegeConfirm(isPresented: isPresented, onCancel: onCancel, onConfirm: onConfirm))
    }
}
