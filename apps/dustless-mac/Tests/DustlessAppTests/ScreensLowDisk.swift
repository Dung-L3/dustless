import AppKit
import DustlessKit
import Foundation
import SwiftUI
import Testing
@testable import DustlessApp

@MainActor
extension Screens {
    static func lowDiskMonitor(free: UInt64, name: String? = "Macintosh HD") -> LowDiskMonitor {
        let monitor = LowDiskMonitor(provider: { FreeSpaceReading(freeBytes: free, volumeName: name) })
        monitor.check()
        return monitor
    }

    static func iconBase() -> NSImage {
        let symbol = NSImage(systemSymbolName: "leaf.fill", accessibilityDescription: nil) ?? NSImage()
        let configured = symbol.withSymbolConfiguration(.init(pointSize: 18, weight: .regular)) ?? symbol
        configured.size = NSSize(width: 18, height: 18)
        configured.isTemplate = true
        return configured
    }

    static func menuBarLowDisk() -> Screen {
        Screen(
            name: "menubar-low-disk",
            width: 320,
            height: 860,
            stable: false,
            make: { language in
                let settings = TestData.settings(language)
                let store = try TestData.store(
                    memory: try TestData.memoryReport(),
                    apps: try TestData.apps(),
                    files: try TestData.largeFiles()
                )
                return AnyView(
                    MenuBarContent(
                        store: store,
                        router: AppRouter(),
                        net: NetControl(),
                        awdl: AwdlControl(),
                        power: PowerControl.shared,
                        lowDisk: lowDiskMonitor(free: 9_019_431_322),
                        onOpenWindow: {}
                    )
                    .environmentObject(settings)
                    .environmentObject(store)
                )
            }
        )
    }

    static func menuBarIcons() -> Screen {
        Screen(
            name: "menubar-icon",
            width: 200,
            height: 100,
            stable: true,
            make: { _ in
                let base = iconBase()
                return AnyView(
                    HStack(spacing: Theme.Space.l) {
                        Image(nsImage: base)
                            .renderingMode(.template)
                            .resizable()
                            .frame(width: 72, height: 72)
                        Image(nsImage: MenuBarIcon.badged(base))
                            .renderingMode(.template)
                            .resizable()
                            .frame(width: 72, height: 72)
                    }
                    .foregroundStyle(Theme.Palette.textPrimary)
                    .padding(Theme.Space.m)
                    .background(Theme.Palette.ink)
                )
            }
        )
    }
}
