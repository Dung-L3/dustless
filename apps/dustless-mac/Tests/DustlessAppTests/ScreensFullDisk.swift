import SwiftUI
@testable import DustlessApp

@MainActor
extension Screens {
    private static func fdaOnboarding(_ name: String, _ access: FullDiskAccess) -> Screen {
        Screen(
            name: name,
            width: 560,
            height: 440,
            stable: false,
            make: { language in
                let settings = TestData.settings(language)
                let store = ScanStore(preview: ScanStore.Preview(fullDiskAccess: access))
                return AnyView(
                    OnboardingSheet(store: store, startPage: 2)
                        .environmentObject(settings)
                )
            }
        )
    }

    private static func fdaNotice(_ name: String, _ access: FullDiskAccess) -> Screen {
        Screen(
            name: name,
            width: 700,
            height: 220,
            stable: false,
            make: { language in
                let settings = TestData.settings(language)
                let store = ScanStore(
                    preview: ScanStore.Preview(scanPermission: .required, fullDiskAccess: access)
                )
                return AnyView(
                    ScanPermissionNotice(store: store)
                        .environmentObject(settings)
                        .padding(Theme.Space.page)
                        .frame(width: 700, height: 220, alignment: .topLeading)
                        .background(Theme.Palette.ink)
                )
            }
        )
    }

    static func fullDiskScreens() -> [Screen] {
        [
            fdaOnboarding("onboarding-3-fda-granted", .granted),
            fdaOnboarding("onboarding-3-fda-denied", .denied),
            fdaOnboarding("onboarding-3-fda-unknown", .unknown),
            fdaNotice("permission-fda-granted", .granted),
            fdaNotice("permission-fda-denied", .denied),
            fdaNotice("permission-fda-unknown", .unknown),
        ]
    }
}
