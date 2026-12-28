import Combine
import Foundation
import IOKit.ps

@MainActor
final class PowerSourceMonitor: ObservableObject {
    static let shared = PowerSourceMonitor()

    @Published private(set) var isOnBattery: Bool
    @Published private(set) var hasBattery: Bool

    private var source: CFRunLoopSource?

    private init() {
        let snapshot = Self.read()
        isOnBattery = snapshot.onBattery
        hasBattery = snapshot.hasBattery
        if let source = IOPSNotificationCreateRunLoopSource({ _ in
            Task { @MainActor in PowerSourceMonitor.shared.refresh() }
        }, nil)?.takeRetainedValue() {
            CFRunLoopAddSource(CFRunLoopGetMain(), source, .defaultMode)
            self.source = source
        }
    }

    func refresh() {
        let snapshot = Self.read()
        if isOnBattery != snapshot.onBattery { isOnBattery = snapshot.onBattery }
        if hasBattery != snapshot.hasBattery { hasBattery = snapshot.hasBattery }
    }

    private static func read() -> (onBattery: Bool, hasBattery: Bool) {
        guard let blob = IOPSCopyPowerSourcesInfo()?.takeRetainedValue() else {
            return (false, false)
        }
        let provider = IOPSGetProvidingPowerSourceType(blob)?.takeUnretainedValue() as String?
        let onBattery = provider == (kIOPSBatteryPowerValue as String)
        guard let list = IOPSCopyPowerSourcesList(blob)?.takeRetainedValue() as? [CFTypeRef] else {
            return (onBattery, false)
        }
        let hasBattery = list.contains { source in
            guard let description = IOPSGetPowerSourceDescription(blob, source)?
                .takeUnretainedValue() as? [String: Any] else { return false }
            return description[kIOPSTypeKey] as? String == (kIOPSInternalBatteryType as String)
        }
        return (onBattery, hasBattery)
    }
}
