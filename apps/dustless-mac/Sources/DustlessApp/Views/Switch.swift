import SwiftUI

struct DustlessSwitchStyle: ToggleStyle {
    @Environment(\.isEnabled) private var isEnabled

    func makeBody(configuration: Configuration) -> some View {
        Button {
            configuration.$isOn.wrappedValue.toggle()
        } label: {
            HStack(spacing: Theme.Space.m) {
                configuration.label
                    .font(Theme.Font.body)
                    .foregroundStyle(isEnabled ? Theme.Palette.textPrimary : Theme.Palette.textMuted)
                Spacer(minLength: Theme.Space.m)
                DustlessSwitchTrack(isOn: configuration.isOn, isEnabled: isEnabled)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(!isEnabled)
    }
}

struct DustlessSwitchCompactStyle: ToggleStyle {
    @Environment(\.isEnabled) private var isEnabled

    func makeBody(configuration: Configuration) -> some View {
        Button {
            configuration.$isOn.wrappedValue.toggle()
        } label: {
            DustlessSwitchTrack(isOn: configuration.isOn, isEnabled: isEnabled)
                .padding(.vertical, Theme.Space.xs)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(!isEnabled)
    }
}

struct DustlessSwitch: View {
    @Binding var isOn: Bool
    let label: String

    var body: some View {
        Toggle(isOn: $isOn) {
            Text(label)
        }
        .toggleStyle(DustlessSwitchCompactStyle())
        .accessibilityLabel(label)
    }
}

struct DustlessSwitchTrack: View {
    let isOn: Bool
    let isEnabled: Bool
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        ZStack(alignment: .leading) {
            Capsule(style: .continuous)
                .fill(isOn ? Theme.Palette.accent : Theme.Palette.hairline)
            Capsule(style: .continuous)
                .stroke(
                    isOn ? Theme.Palette.accentDeep.opacity(0.55) : Theme.Palette.textMuted.opacity(0.35),
                    lineWidth: 1
                )
            Circle()
                .fill(isOn ? Theme.Palette.onAccent : Theme.Palette.textSecondary)
                .frame(width: 16, height: 16)
                .padding(2)
                .offset(x: isOn ? 16 : 0)
                .shadow(color: Color.black.opacity(0.22), radius: 1.5, y: 0.5)
        }
        .frame(width: 36, height: 20)
        .opacity(isEnabled ? 1 : 0.4)
        .animation(Motion.gated(reduceMotion, Motion.control), value: isOn)
    }
}
