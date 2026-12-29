import SwiftUI

struct ModuleTile: View {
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
