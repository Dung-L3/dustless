import AppKit
import Combine
import DustlessKit
import Foundation

@MainActor
final class PowerControl: ObservableObject {
    static var privilegePath: String { PrivilegePaths.power }

    static let shared = PowerControl()

    @Published private(set) var isOn = false
    @Published private(set) var isOnBattery = false
    @Published private(set) var hasBattery = false
    @Published private(set) var lowPowerModeBattery: Bool?
    @Published private(set) var privilegeInstalled = false
    @Published private(set) var busy = false
    @Published private(set) var error: L10nText?

    private let store = SettingsStore()
    private let powerMonitor = PowerSourceMonitor.shared
    private var activity: NSObjectProtocol?
    private var powerSubscription: AnyCancellable?
    private var started = false

    private enum Key {
        static let restoreLowPowerMode = "dustless.vmMode.restoreLowPowerMode"
    }

    private init() {
        isOnBattery = powerMonitor.isOnBattery
        hasBattery = powerMonitor.hasBattery
        privilegeInstalled = FileManager.default.fileExists(atPath: Self.privilegePath)
    }

    func start() async {
        guard !started else { return }
        started = true
        powerSubscription = powerMonitor.$isOnBattery
            .combineLatest(powerMonitor.$hasBattery)
            .sink { [weak self] onBattery, hasBattery in
                guard let self else { return }
                self.isOnBattery = onBattery
                self.hasBattery = hasBattery
            }
        await restorePending()
        await refresh()
    }

    func refresh() async {
        privilegeInstalled = FileManager.default.fileExists(atPath: Self.privilegePath)
        do {
            let report = try await DustlessCLI.resolve().power()
            lowPowerModeBattery = report.lowPowerModeBattery
            error = nil
        } catch {
            self.error = Self.describe(error)
        }
    }

    func setVMmode(_ on: Bool) async {
        guard !busy, on != isOn else { return }
        busy = true
        defer { busy = false }
        if on {
            guard privilegeInstalled else {
                error = L10nText("powerNeedsPrivilege")
                return
            }
            do {
                let report = try await DustlessCLI.resolve().power()
                lowPowerModeBattery = report.lowPowerModeBattery
                guard let previous = report.lowPowerModeBattery else {
                    error = L10nText("powerStatusUnknown")
                    return
                }
                beginActivity()
                isOn = true
                error = nil
                if previous {
                    store.set(true, forKey: Key.restoreLowPowerMode)
                    await applyLowPower(false)
                }
            } catch {
                self.error = Self.describe(error)
            }
        } else {
            endActivity()
            isOn = false
            let shouldRestore = (store.object(Key.restoreLowPowerMode) as? Bool) == true
            if shouldRestore {
                await applyLowPower(true)
            }
            store.set(nil, forKey: Key.restoreLowPowerMode)
        }
    }

    @discardableResult
    func installPrivilege() async -> Bool {
        guard !busy else { return false }
        busy = true
        AutoCloseGate.shared.begin()
        defer {
            AutoCloseGate.shared.end()
            busy = false
        }
        do {
            let privilege = try await DustlessCLI.resolve().powerPrivilege()
            guard Self.isExpectedRule(privilege) else {
                error = L10nText("powerInstallFailed")
                return false
            }
            let staging = FileManager.default.temporaryDirectory
                .appendingPathComponent("dustless-power-\(UUID().uuidString)")
            try privilege.rule.write(to: staging, atomically: true, encoding: .utf8)
            defer { try? FileManager.default.removeItem(at: staging) }

            try await runAdmin(
                "\(Self.visudoTool) -cf \(sh(staging.path))"
                    + " && \(Self.installTool) -m 0440 -o root -g wheel \(sh(staging.path)) \(sh(privilege.path))"
            )
            privilegeInstalled = FileManager.default.fileExists(atPath: Self.privilegePath)
            error = privilegeInstalled ? nil : L10nText("powerInstallFailed")
            return privilegeInstalled
        } catch {
            self.error = Self.describe(error)
            return false
        }
    }

    func removePrivilege() async {
        guard !busy else { return }
        if isOn {
            await setVMmode(false)
        }
        busy = true
        AutoCloseGate.shared.begin()
        defer {
            AutoCloseGate.shared.end()
            busy = false
        }
        do {
            try await runAdmin("\(Self.rmTool) -f \(sh(Self.privilegePath))")
            privilegeInstalled = FileManager.default.fileExists(atPath: Self.privilegePath)
            store.set(nil, forKey: Key.restoreLowPowerMode)
            error = nil
        } catch {
            self.error = Self.describe(error)
        }
    }

    func restoreOnTerminate() {
        guard isOn, (store.object(Key.restoreLowPowerMode) as? Bool) == true else { return }
        let process = Process()
        process.executableURL = URL(fileURLWithPath: Self.sudoTool)
        process.arguments = ["-n", Self.pmsetTool, "-b", "lowpowermode", "1"]
        process.standardOutput = FileHandle.nullDevice
        process.standardError = FileHandle.nullDevice
        do {
            try process.run()
            process.waitUntilExit()
            if process.terminationStatus == 0 {
                store.set(nil, forKey: Key.restoreLowPowerMode)
            }
        } catch {
            return
        }
    }

    private func applyLowPower(_ on: Bool) async {
        do {
            let report = try await DustlessCLI.resolve().setLowPowerMode(on: on)
            lowPowerModeBattery = report.lowPowerModeBattery
            if report.lowPowerModeBattery == on {
                error = nil
            } else {
                error = L10nText(on ? "powerRestoreFailed" : "powerLowPowerFailed")
            }
        } catch {
            self.error = Self.describe(error)
        }
    }

    private func beginActivity() {
        guard activity == nil else { return }
        activity = ProcessInfo.processInfo.beginActivity(
            options: [.userInitiated, .idleSystemSleepDisabled],
            reason: "Dustless VM mode"
        )
    }

    private func endActivity() {
        guard let activity else { return }
        ProcessInfo.processInfo.endActivity(activity)
        self.activity = nil
    }

    private func restorePending() async {
        guard (store.object(Key.restoreLowPowerMode) as? Bool) == true else { return }
        guard privilegeInstalled else { return }
        do {
            let report = try await DustlessCLI.resolve().setLowPowerMode(on: true)
            lowPowerModeBattery = report.lowPowerModeBattery
            if report.lowPowerModeBattery == true {
                store.set(nil, forKey: Key.restoreLowPowerMode)
            } else {
                error = L10nText("powerRestoreFailed")
            }
        } catch {
            self.error = Self.describe(error)
        }
    }

    private static let installTool = "/usr/bin/install"
    private static let visudoTool = "/usr/sbin/visudo"
    private static let rmTool = "/bin/rm"
    private static let sudoTool = "/usr/bin/sudo"
    private static let pmsetTool = "/usr/bin/pmset"
    private static let expectedCommands = [
        "/usr/bin/pmset -b lowpowermode 0",
        "/usr/bin/pmset -b lowpowermode 1",
    ]

    private static func isExpectedRule(_ privilege: PowerPrivilege) -> Bool {
        guard privilege.path == privilegePath else { return false }
        guard privilege.allowed == expectedCommands else { return false }
        let user = privilege.user
        guard !user.isEmpty else { return false }
        guard user.allSatisfy({ $0.isASCII && ($0.isLetter || $0.isNumber || "._-".contains($0)) }) else {
            return false
        }
        return privilege.rule == "\(user) ALL=(root) NOPASSWD: \(privilege.allowed.joined(separator: ", "))\n"
    }

    private func runAdmin(_ shell: String) async throws {
        let literal = shell
            .replacingOccurrences(of: "\\", with: "\\\\")
            .replacingOccurrences(of: "\"", with: "\\\"")
        let status = try await Task.detached(priority: .userInitiated) {
            let process = Process()
            process.executableURL = URL(fileURLWithPath: "/usr/bin/osascript")
            process.arguments = ["-e", "do shell script \"\(literal)\" with administrator privileges"]
            process.standardOutput = FileHandle.nullDevice
            process.standardError = FileHandle.nullDevice
            try process.run()
            process.waitUntilExit()
            return process.terminationStatus
        }.value
        guard status == 0 else { throw DustlessError.exited(status: status, stderr: "") }
    }

    private func sh(_ value: String) -> String {
        "'" + value.replacingOccurrences(of: "'", with: "'\\''") + "'"
    }

    private static func describe(_ error: Error) -> L10nText { ScanStore.describe(error) }
}
