import AppKit
import SwiftUI

@MainActor
enum MenuBarIcon {
    static let image: NSImage? = {
        guard let url = Bundle.main.url(forResource: "MenuBarIcon", withExtension: "png"),
              let image = NSImage(contentsOf: url) else { return nil }
        image.size = NSSize(width: 18, height: 18)
        image.isTemplate = true
        image.accessibilityDescription = "Dustless"
        return image
    }()

    static let lowDiskImage: NSImage? = image.map { badged($0) }

    static func badged(_ base: NSImage) -> NSImage {
        nonisolated(unsafe) let source = base
        let badgeSize: CGFloat = 10
        let image = NSImage(size: base.size, flipped: false) { rect in
            source.draw(in: rect)
            let badge = NSRect(x: rect.maxX - badgeSize, y: rect.minY, width: badgeSize, height: badgeSize)
            NSGraphicsContext.current?.compositingOperation = .clear
            NSBezierPath(ovalIn: badge.insetBy(dx: -1.5, dy: -1.5)).fill()
            NSGraphicsContext.current?.compositingOperation = .sourceOver
            let configuration = NSImage.SymbolConfiguration(pointSize: badgeSize, weight: .bold)
            NSImage(systemSymbolName: "exclamationmark.circle.fill", accessibilityDescription: nil)?
                .withSymbolConfiguration(configuration)?
                .draw(in: badge)
            return true
        }
        image.isTemplate = true
        return image
    }
}

struct MenuBarLabel: View {
    @ObservedObject var settings: AppSettings
    @ObservedObject var monitor: LowDiskMonitor

    var body: some View {
        if let warning = monitor.warning(threshold: settings.lowDiskThreshold) {
            icon(lowDisk: true)
                .accessibilityLabel("Dustless · \(settings.lowDiskMessage(warning))")
        } else {
            icon(lowDisk: false)
        }
    }

    @ViewBuilder
    private func icon(lowDisk: Bool) -> some View {
        if let image = lowDisk ? MenuBarIcon.lowDiskImage : MenuBarIcon.image {
            Image(nsImage: image)
        } else {
            Image(systemName: lowDisk ? "exclamationmark.triangle.fill" : "leaf.fill")
        }
    }
}
