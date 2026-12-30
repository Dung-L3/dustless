import AppKit
import DustlessKit
import Foundation
import SwiftUI
import Testing
@testable import DustlessApp

@MainActor
extension Screens {
    private static func storageBar(
        _ name: String,
        width: CGFloat,
        height: CGFloat,
        green: UInt64?,
        yellow: UInt64?,
        scannedAt: Date?
    ) -> Screen {
        Screen(
            name: name,
            width: width,
            height: height,
            stable: false,
            make: { language in
                let settings = TestData.settings(language)
                let model = StorageBarModel(
                    volume: StartupVolume(total: TestData.space.total, available: TestData.space.available),
                    green: green,
                    yellow: yellow
                )
                return AnyView(
                    StorageBarView(model: model, scannedAt: scannedAt)
                        .padding(Theme.Space.page)
                        .frame(width: width, height: height, alignment: .topLeading)
                        .background(Theme.Palette.ink)
                        .environmentObject(settings)
                )
            }
        )
    }

    static func storageBarScreens() -> [Screen] {
        [
            storageBar("storage-bar-no-scan", width: 760, height: 200, green: nil, yellow: nil, scannedAt: nil),
            storageBar(
                "storage-bar-scanned",
                width: 760,
                height: 200,
                green: 34_000_000_000,
                yellow: 28_000_000_000,
                scannedAt: Date()
            ),
            storageBar(
                "storage-bar-stale",
                width: 760,
                height: 220,
                green: 34_000_000_000,
                yellow: 28_000_000_000,
                scannedAt: Date(timeIntervalSinceNow: -7_200)
            ),
            storageBar(
                "storage-bar-tiny",
                width: 760,
                height: 200,
                green: 3_400_000,
                yellow: 0,
                scannedAt: Date()
            ),
            storageBar(
                "storage-bar-narrow",
                width: 420,
                height: 330,
                green: 34_000_000_000,
                yellow: 28_000_000_000,
                scannedAt: Date()
            ),
        ]
    }

    private static func onboarding(_ page: Int, scanned: Bool) -> Screen {
        Screen(
            name: "onboarding-\(page + 1)",
            width: 560,
            height: 440,
            stable: false,
            make: { language in
                let settings = TestData.settings(language)
                let store = scanned
                    ? try TestData.store()
                    : ScanStore(preview: ScanStore.Preview())
                return AnyView(
                    OnboardingSheet(store: store, startPage: page)
                        .environmentObject(settings)
                )
            }
        )
    }

    static func onboardingScreens() -> [Screen] {
        [
            onboarding(0, scanned: false),
            onboarding(1, scanned: false),
            onboarding(2, scanned: false),
            Screen(
                name: "onboarding-3-scanned",
                width: 560,
                height: 440,
                stable: false,
                make: { language in
                    let settings = TestData.settings(language)
                    let store = try TestData.store()
                    return AnyView(
                        OnboardingSheet(store: store, startPage: 2)
                            .environmentObject(settings)
                    )
                }
            ),
        ]
    }
}
