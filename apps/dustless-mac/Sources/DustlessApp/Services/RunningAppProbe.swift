import AppKit
import Darwin
import Foundation

extension RunningAppIdentity {
    struct Sighting {
        let pid: pid_t
        let bundlePath: String?
        let executablePath: String?
    }

    typealias Source = () -> [Sighting]

    static func sighting(_ app: NSRunningApplication) -> Sighting {
        Sighting(
            pid: app.processIdentifier,
            bundlePath: app.bundleURL?.path,
            executablePath: executablePath(pid: app.processIdentifier) ?? app.executableURL?.path
        )
    }

    static func executablePath(pid: pid_t) -> String? {
        var buffer = [CChar](repeating: 0, count: 4 * Int(MAXPATHLEN))
        let length = proc_pidpath(pid, &buffer, UInt32(buffer.count))
        guard length > 0 else { return nil }
        return String(decoding: buffer.prefix(Int(length)).map { UInt8(bitPattern: $0) }, as: UTF8.self)
    }

    static func launchServicesSource(bundleId: String) -> Source {
        { NSRunningApplication.runningApplications(withBundleIdentifier: bundleId).map(sighting) }
    }

    static func workspaceSource() -> [Sighting] {
        NSWorkspace.shared.runningApplications.map(sighting)
    }

    static func isAlive(_ pid: pid_t) -> Bool {
        kill(pid, 0) == 0 || errno == EPERM
    }

    static func inside(_ sighting: Sighting, appPath: String) -> Bool {
        if isSamePath(sighting.bundlePath, appPath) { return true }
        guard let executable = sighting.executablePath else { return false }
        return canonical(executable).hasPrefix(canonical(appPath) + "/")
    }

    static func isRunning(
        appPath: String,
        sources: [Source],
        alive: (pid_t) -> Bool = isAlive
    ) -> Bool {
        sources.contains { source in
            source().contains { inside($0, appPath: appPath) && alive($0.pid) }
        }
    }

    static func isRunning(bundleId: String, appPath: String) -> Bool {
        isRunning(appPath: appPath, sources: [launchServicesSource(bundleId: bundleId), workspaceSource])
    }

    static func runningInstances(bundleId: String, appPath: String) -> [NSRunningApplication] {
        let byBundle = running(bundleId: bundleId, appPath: appPath)
        let known = Set(byBundle.map(\.processIdentifier))
        let extra = NSWorkspace.shared.runningApplications.filter {
            !known.contains($0.processIdentifier) && inside(sighting($0), appPath: appPath)
        }
        return byBundle + extra
    }
}
