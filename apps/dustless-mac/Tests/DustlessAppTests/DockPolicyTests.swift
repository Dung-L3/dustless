import AppKit
import Testing
@testable import DustlessApp

struct DockPolicyTests {
    @Test func theDockIconShowsOnlyWhileTheMainWindowIsOpen() {
        #expect(AppSettings.activationPolicy(showInDock: true, mainWindowOpen: true) == .regular)
        #expect(AppSettings.activationPolicy(showInDock: true, mainWindowOpen: false) == .accessory)
        #expect(AppSettings.activationPolicy(showInDock: false, mainWindowOpen: true) == .accessory)
        #expect(AppSettings.activationPolicy(showInDock: false, mainWindowOpen: false) == .accessory)
    }
}
