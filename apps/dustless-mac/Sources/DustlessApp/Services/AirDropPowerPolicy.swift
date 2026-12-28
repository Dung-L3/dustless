import AppKit
import Combine
import DustlessKit
import Foundation

@MainActor
final class AirDropPowerPolicy {
    static let shared = AirDropPowerPolicy()

    private weak var settings: AppSettings?
    private weak var awdl: AwdlControl?
    private var powerSubscription: AnyCancellable?
    private var privilegeSubscription: AnyCancellable?
    private var settingSubscription: AnyCancellable?
    private var wakeObserver: NSObjectProtocol?
    private var started = false
    private var working = false
    private var pending = false

    private init() {}

    func start(settings: AppSettings, awdl: AwdlControl) {
        self.settings = settings
        self.awdl = awdl
        guard !started else { return }
        started = true
        powerSubscription = PowerSourceMonitor.shared.$isOnBattery
            .removeDuplicates()
            .dropFirst()
            .sink { _ in
                Task { @MainActor in AirDropPowerPolicy.shared.apply() }
            }
        privilegeSubscription = awdl.$privilegeInstalled
            .removeDuplicates()
            .dropFirst()
            .sink { installed in
                guard installed else { return }
                Task { @MainActor in AirDropPowerPolicy.shared.apply() }
            }
        settingSubscription = settings.$autoAirDropOnBattery
            .removeDuplicates()
            .dropFirst()
            .sink { enabled in
                guard enabled else { return }
                Task { @MainActor in AirDropPowerPolicy.shared.apply() }
            }
        wakeObserver = NSWorkspace.shared.notificationCenter.addObserver(
            forName: NSWorkspace.didWakeNotification,
            object: nil,
            queue: .main
        ) { _ in
            Task { @MainActor in AirDropPowerPolicy.shared.apply() }
        }
        apply()
    }

    func setAuto(_ enabled: Bool, settings: AppSettings) {
        self.settings = settings
        settings.autoAirDropOnBattery = enabled
    }

    func apply() {
        guard let settings, settings.autoAirDropOnBattery, let awdl else { return }
        if working {
            pending = true
            return
        }
        working = true
        Task { @MainActor in
            await settle(awdl)
            working = false
            if pending {
                pending = false
                apply()
            }
        }
    }

    private func settle(_ awdl: AwdlControl) async {
        guard let settings, settings.autoAirDropOnBattery else { return }
        if awdl.state == nil { await awdl.refresh() }
        var attempts = 0
        while awdl.busy && attempts < 20 {
            try? await Task.sleep(for: .milliseconds(100))
            attempts += 1
        }
        guard !awdl.busy,
              settings.autoAirDropOnBattery,
              awdl.privilegeInstalled,
              let state = awdl.state,
              state != .absent else { return }
        let desired = Self.desiredState(onBattery: PowerSourceMonitor.shared.isOnBattery)
        guard state != desired else { return }
        await awdl.setEnabled(desired == .on)
    }

    nonisolated static func desiredState(onBattery: Bool) -> AwdlState {
        onBattery ? .off : .on
    }
}
