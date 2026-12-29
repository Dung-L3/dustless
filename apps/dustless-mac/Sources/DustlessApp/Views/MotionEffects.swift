import Pow
import SwiftUI

struct MeasuredChange<V: Equatable>: ViewModifier {
    let value: V
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    func body(content: Content) -> some View {
        content
            .contentTransition(reduceMotion ? .opacity : .numericText())
            .animation(Motion.gated(reduceMotion, Motion.control), value: value)
    }
}

struct Celebrate<V: Equatable>: ViewModifier {
    let trigger: V
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    func body(content: Content) -> some View {
        content.changeEffect(
            .spray(origin: .center) {
                Image(systemName: "sparkle")
                    .font(.system(size: 10, weight: .bold))
                    .foregroundStyle(Theme.Palette.accent)
            },
            value: trigger,
            isEnabled: !reduceMotion
        )
    }
}

struct ScanActivityIcon: View {
    let active: Bool
    var size: CGFloat = 12

    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        Image(systemName: "sparkle.magnifyingglass")
            .font(.system(size: size, weight: .semibold))
            .foregroundStyle(Theme.Palette.accent)
            .symbolEffect(.variableColor.iterative.reversing, options: .repeating, isActive: active && !reduceMotion)
            .frame(width: size + 4, height: size + 4)
            .accessibilityHidden(true)
    }
}

extension View {
    func measuredChange<V: Equatable>(_ value: V) -> some View {
        modifier(MeasuredChange(value: value))
    }

    func celebrate<V: Equatable>(on trigger: V) -> some View {
        modifier(Celebrate(trigger: trigger))
    }
}

extension AnyTransition {
    static func moduleEnter(_ reduceMotion: Bool) -> AnyTransition {
        reduceMotion
            ? .opacity
            : .asymmetric(
                insertion: .opacity.combined(with: .offset(y: 10)).combined(with: .scale(scale: 0.985, anchor: .top)),
                removal: .opacity
            )
    }

    static func resultCard(_ reduceMotion: Bool) -> AnyTransition {
        reduceMotion ? .opacity : .asymmetric(insertion: .movingParts.pop(Theme.Palette.accent), removal: .opacity)
    }

    static func cleanedRow(_ reduceMotion: Bool) -> AnyTransition {
        reduceMotion ? .opacity : .asymmetric(insertion: .opacity, removal: .movingParts.vanish(Theme.Palette.accent))
    }

    static func disclosure(_ reduceMotion: Bool) -> AnyTransition {
        reduceMotion ? .opacity : .opacity.combined(with: .offset(y: -6))
    }
}
