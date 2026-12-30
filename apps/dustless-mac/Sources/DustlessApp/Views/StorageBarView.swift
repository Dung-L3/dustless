import DustlessKit
import SwiftUI

extension StorageBarModel.Part {
    var tint: Color {
        switch self {
        case .others: Theme.Palette.textMuted.opacity(0.55)
        case .reclaimable: Theme.Palette.accent
        case .green: Tier.green.tint
        case .yellow: Tier.yellow.tint
        case .free: Theme.Palette.hover
        }
    }

    var labelKey: String {
        switch self {
        case .others: "storageBarOthers"
        case .reclaimable: "storageBarReclaimable"
        case .green: L10n.tierKey(.green)
        case .yellow: L10n.tierKey(.yellow)
        case .free: "storageBarFree"
        }
    }
}

struct StorageBarView: View {
    let model: StorageBarModel
    let scannedAt: Date?

    @EnvironmentObject private var settings: AppSettings
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s) {
            Text(settings.t("storageBarTitle"))
                .font(Theme.Font.section)
                .foregroundStyle(Theme.Palette.textPrimary)
            bar
            legend
            if let age {
                Text(settings.t("storageBarAge", ["age": age]))
                    .font(Theme.Font.caption)
                    .foregroundStyle(Theme.Palette.textMuted)
                    .accessibilityIdentifier("overview.storageBar.age")
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .surfaceCard(padding: Theme.Space.m)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(summary)
        .accessibilityIdentifier("overview.storageBar")
    }

    private var bar: some View {
        GeometryReader { proxy in
            let widths = model.widths(totalWidth: Int(proxy.size.width))
            HStack(spacing: 0) {
                ForEach(Array(zip(model.segments, widths)), id: \.0.id) { item, width in
                    Rectangle()
                        .fill(item.part.tint)
                        .frame(width: CGFloat(width))
                }
            }
            .frame(width: proxy.size.width, alignment: .leading)
            .animation(Motion.gated(reduceMotion, Motion.section), value: widths)
        }
        .frame(height: 12)
        .background(Theme.Palette.hover, in: .capsule)
        .clipShape(.capsule)
        .overlay { Capsule().stroke(Theme.Palette.hairline, lineWidth: 1) }
    }

    private var legend: some View {
        LazyVGrid(
            columns: [GridItem(.adaptive(minimum: 150), spacing: Theme.Space.m, alignment: .leading)],
            alignment: .leading,
            spacing: Theme.Space.s
        ) {
            ForEach(model.items) { item in
                HStack(alignment: .top, spacing: 6) {
                    swatch(item.part)
                    VStack(alignment: .leading, spacing: 1) {
                        Text(label(item.part))
                            .font(Theme.Font.caption)
                            .foregroundStyle(Theme.Palette.textSecondary)
                            .lineLimit(1)
                        Text(value(item))
                            .font(Theme.Font.number(.semibold, size: 12))
                            .foregroundStyle(Theme.Palette.textPrimary)
                            .lineLimit(1)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
    }

    @ViewBuilder
    private func swatch(_ part: StorageBarModel.Part) -> some View {
        if part == .reclaimable {
            RoundedRectangle(cornerRadius: 3, style: .continuous)
                .stroke(part.tint, style: StrokeStyle(lineWidth: 1.5, dash: [2, 2]))
                .frame(width: 10, height: 10)
                .padding(.top, 2)
        } else {
            RoundedRectangle(cornerRadius: 3, style: .continuous)
                .fill(part.tint)
                .overlay {
                    RoundedRectangle(cornerRadius: 3, style: .continuous)
                        .stroke(Theme.Palette.hairline, lineWidth: 1)
                }
                .frame(width: 10, height: 10)
                .padding(.top, 2)
        }
    }

    private func label(_ part: StorageBarModel.Part) -> String {
        settings.t(part.labelKey)
    }

    private func value(_ item: StorageBarModel.Item) -> String {
        item.bytes.map(ByteFormat.string) ?? "—"
    }

    private var summary: String {
        let parts = model.items.map { "\(label($0.part)): \(value($0))" }
        return "\(settings.t("storageBarTitle")): " + parts.joined(separator: ", ")
    }

    private var age: String? {
        guard model.hasScan, let scannedAt,
              Date().timeIntervalSince(scannedAt) >= StorageBarModel.staleAfter else { return nil }
        return settings.relativeAge(since: scannedAt)
    }
}
