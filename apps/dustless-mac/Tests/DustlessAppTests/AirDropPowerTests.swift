import DustlessKit
import Testing
@testable import DustlessApp

@Suite("AirDrop power policy")
struct AirDropPowerTests {
    @Test func batteryTurnsAirDropOffAndPowerTurnsItOn() {
        #expect(AirDropPowerPolicy.desiredState(onBattery: true) == .off)
        #expect(AirDropPowerPolicy.desiredState(onBattery: false) == .on)
    }
}
