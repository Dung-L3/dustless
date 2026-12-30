import Foundation

public enum DustlessError: LocalizedError {
    case launchFailed(String)
    case exited(status: Int32, stderr: String)
    case timedOut(Int)
    case unreadableOutput(String)

    public var errorDescription: String? {
        switch self {
        case .launchFailed(let reason):
            return "Could not start the dustless engine: \(reason)"
        case .exited(let status, let stderr):
            let detail = stderr.trimmingCharacters(in: .whitespacesAndNewlines)
            return detail.isEmpty
                ? "The dustless engine exited with status \(status)."
                : "The dustless engine failed (status \(status)): \(detail)"
        case .timedOut(let seconds):
            return "The dustless engine did not finish within \(seconds) seconds."
        case .unreadableOutput(let reason):
            return "The dustless engine returned output this app could not read: \(reason)"
        }
    }

    public var localized: L10nText {
        switch self {
        case .launchFailed(let reason):
            return L10nText("errLaunchFailed", ["reason": reason])
        case .exited(let status, let stderr):
            let detail = stderr.trimmingCharacters(in: .whitespacesAndNewlines)
            return detail.isEmpty
                ? L10nText("errExited", ["status": "\(status)"])
                : L10nText("errExitedDetail", ["status": "\(status)", "detail": detail])
        case .timedOut(let seconds):
            return L10nText("errTimedOut", ["seconds": "\(seconds)"])
        case .unreadableOutput(let reason):
            return L10nText("errUnreadable", ["reason": reason])
        }
    }
}

public struct EngineRun: Sendable {
    public let data: Data
    public let status: Int32
    public let stderr: String

    public init(data: Data, status: Int32, stderr: String) {
        self.data = data
        self.status = status
        self.stderr = stderr
    }
}

public protocol EngineLauncher: Sendable {
    func launch(executable: URL, arguments: [String], timeout: Int) async throws -> EngineRun
}

public struct ProcessLauncher: EngineLauncher {
    public init() {}

    public func launch(executable tool: URL, arguments: [String], timeout: Int) async throws -> EngineRun {
        try await withCheckedThrowingContinuation { (continuation: CheckedContinuation<EngineRun, Error>) in
            let running = RunningProcess()
            let outURL = FileManager.default.temporaryDirectory
                .appendingPathComponent("dustless-out-\(UUID().uuidString)")
            let errURL = FileManager.default.temporaryDirectory
                .appendingPathComponent("dustless-err-\(UUID().uuidString)")
            let queue = DispatchQueue(label: "dustless.engine", qos: .userInitiated)

            queue.async {
                FileManager.default.createFile(atPath: outURL.path, contents: nil)
                FileManager.default.createFile(atPath: errURL.path, contents: nil)
                guard let outHandle = FileHandle(forWritingAtPath: outURL.path),
                      let errHandle = FileHandle(forWritingAtPath: errURL.path) else {
                    try? FileManager.default.removeItem(at: outURL)
                    try? FileManager.default.removeItem(at: errURL)
                    continuation.resume(throwing: DustlessError.launchFailed("the engine output file could not be opened"))
                    return
                }
                let process = Process()
                process.executableURL = tool
                process.arguments = arguments
                process.standardOutput = outHandle
                process.standardError = errHandle
                do {
                    try process.run()
                } catch {
                    outHandle.closeFile()
                    errHandle.closeFile()
                    try? FileManager.default.removeItem(at: outURL)
                    try? FileManager.default.removeItem(at: errURL)
                    continuation.resume(throwing: DustlessError.launchFailed(error.localizedDescription))
                    return
                }
                outHandle.closeFile()
                errHandle.closeFile()
                running.attach(process)

                let timedOut = LockedBox(false)
                DispatchQueue.global().asyncAfter(deadline: .now() + .seconds(timeout)) {
                    timedOut.mutate { $0 = true }
                    running.cancel()
                }

                process.waitUntilExit()
                running.finish()

                let out = (try? Data(contentsOf: outURL)) ?? Data()
                let err = (try? Data(contentsOf: errURL)) ?? Data()
                try? FileManager.default.removeItem(at: outURL)
                try? FileManager.default.removeItem(at: errURL)

                if timedOut.read() {
                    continuation.resume(throwing: DustlessError.timedOut(timeout))
                    return
                }

                continuation.resume(returning: EngineRun(
                    data: out,
                    status: process.terminationStatus,
                    stderr: String(data: err, encoding: .utf8) ?? ""
                ))
            }
        }
    }
}

public struct DustlessCLI: Sendable {
    public let executable: URL
    public let timeout: Int
    private let launcher: EngineLauncher

    public init(executable: URL, timeout: Int = 900, launcher: EngineLauncher = ProcessLauncher()) {
        self.executable = executable
        self.timeout = timeout
        self.launcher = launcher
    }

    public static func resolve(timeout: Int = 900) throws -> DustlessCLI {
        DustlessCLI(executable: try BinaryLocator.locate(), timeout: timeout)
    }

    public static func resolve(
        context: BinarySearchContext,
        timeout: Int = 900,
        launcher: EngineLauncher = ProcessLauncher()
    ) throws -> DustlessCLI {
        DustlessCLI(executable: try BinaryLocator.locate(in: context), timeout: timeout, launcher: launcher)
    }

    public func scan() async throws -> ScanReport {
        try await decode(ScanReport.self, from: run(["scan", "--json"]))
    }

    public func apply(only paths: [String]) async throws -> ApplyReport {
        let selection = try writeSelection(paths)
        defer { try? FileManager.default.removeItem(at: selection) }
        return try await decode(
            ApplyReport.self,
            from: run(["apply", "--json", "--yes", "--only-file", selection.path])
        )
    }

    private func writeSelection(_ paths: [String]) throws -> URL {
        #if DUSTLESS_UI_TESTING
        guard let directory = Foundation.ProcessInfo.processInfo.environment["DUSTLESS_SELECTION_DIR"],
              !directory.isEmpty else {
            throw DustlessError.launchFailed("DUSTLESS_SELECTION_DIR is required in the UI-test app")
        }
        let base = URL(fileURLWithPath: directory, isDirectory: true)
        try FileManager.default.createDirectory(at: base, withIntermediateDirectories: true)
        #else
        let base = FileManager.default.temporaryDirectory
        #endif
        let url = base.appendingPathComponent("dustless-only-\(UUID().uuidString).json")
        try JSONEncoder().encode(paths).write(to: url, options: .atomic)
        return url
    }

    public func ignoreList() async throws -> IgnoreList {
        try await decode(IgnoreList.self, from: run(["ignore", "list", "--json"]))
    }

    public func ignoreAdd(ruleId: String, path: String) async throws -> IgnoreChange {
        try await decode(IgnoreChange.self, from: run(["ignore", "add", ruleId, path, "--json"]))
    }

    public func ignoreRemove(ruleId: String, path: String) async throws -> IgnoreChange {
        try await decode(IgnoreChange.self, from: run(["ignore", "remove", ruleId, path, "--json"]))
    }

    public func ram() async throws -> MemoryReport {
        try await decode(MemoryReport.self, from: run(["ram", "--json"]))
    }

    public func apps() async throws -> [InstalledApp] {
        try await decode([InstalledApp].self, from: run(["apps", "--json"]))
    }

    public func uninstallApp(
        path: String,
        purge: Bool = false,
        relatedPaths: [String]? = nil
    ) async throws -> UninstallReport {
        var args = ["apps", "--uninstall", path, "--confirm", "--json"]
        if purge { args.append("--purge") }
        var selection: URL?
        if let relatedPaths {
            if relatedPaths.isEmpty {
                args.append("--bundle-only")
            } else {
                let written = try writeSelection(relatedPaths)
                selection = written
                args.append(contentsOf: ["--related-file", written.path])
            }
        }
        defer { if let selection { try? FileManager.default.removeItem(at: selection) } }
        return try await decode(UninstallReport.self, from: run(args))
    }

    public func uninstallRelated(
        bundleId: String,
        appPath: String,
        relatedPaths: [String],
        purge: Bool = false
    ) async throws -> UninstallReport {
        let selection = try writeSelection(relatedPaths)
        defer { try? FileManager.default.removeItem(at: selection) }
        var args = [
            "apps",
            "--uninstall-related", bundleId,
            "--app", appPath,
            "--related-file", selection.path,
            "--confirm",
            "--json",
        ]
        if purge { args.append("--purge") }
        return try await decode(UninstallReport.self, from: run(args))
    }

    public func largefiles() async throws -> [LargeFile] {
        try await decode([LargeFile].self, from: run(["largefiles", "--json"]))
    }

    public func deleteLargeFile(path: String) async throws -> UninstallReport {
        try await decode(UninstallReport.self, from: run(["largefiles", "--delete", path, "--confirm", "--json"]))
    }

    public func kill(pid: Int, force: Bool = false, sigkill: Bool = false) async throws -> RamKillResult {
        var args = ["ram", "--kill", "\(pid)", "--confirm", "--json"]
        if force { args.append("--force") }
        if sigkill { args.append("--sigkill") }
        return try await decode(RamKillResult.self, from: run(args))
    }

    public func awdl() async throws -> AwdlReport {
        try await decode(AwdlReport.self, from: run(["awdl", "--json"]))
    }

    public func setAwdl(on: Bool) async throws -> AwdlReport {
        try await decode(AwdlReport.self, from: run(["awdl", on ? "--on" : "--off", "--json"]))
    }

    public func awdlPrivilege() async throws -> AwdlPrivilege {
        try await decode(AwdlPrivilege.self, from: run(["awdl", "--print-privilege", "--json"]))
    }

    public func power() async throws -> PowerReport {
        try await decode(PowerReport.self, from: run(["power", "--json"]))
    }

    public func setLowPowerMode(on: Bool) async throws -> PowerReport {
        try await decode(PowerReport.self, from: run(["power", "--low-power-mode", on ? "on" : "off", "--json"]))
    }

    public func powerPrivilege() async throws -> PowerPrivilege {
        try await decode(PowerPrivilege.self, from: run(["power", "--print-privilege", "--json"]))
    }

    public func simulators() async throws -> SimulatorReport {
        try await decode(SimulatorReport.self, from: run(["simulators", "--json"]))
    }

    public func deleteUnavailableSimulators() async throws -> SimulatorReport {
        try await decode(
            SimulatorReport.self,
            from: run(["simulators", "--delete-unavailable", "--confirm", "--json"])
        )
    }

    public func net() async throws -> NetReport {
        try await decode(NetReport.self, from: run(["net", "--advanced", "--json"]))
    }

    public func runNetOp(_ id: String, force: Bool, privilegeInstalled: Bool = false) async throws -> NetReport {
        guard let op = NetOp(rawValue: id) else {
            throw DustlessError.unreadableOutput("unknown network operation \"\(id)\"")
        }
        let arguments = ["net", op.flag, "--json"] + (force ? ["--force"] : [])
        let viaPrompt = op.isAdvanced && !privilegeInstalled
        let result = viaPrompt ? try await runAsRoot(arguments) : try await run(arguments)
        return try decode(NetReport.self, from: result)
    }

    public func netPrivilege() async throws -> NetPrivilege {
        try await decode(NetPrivilege.self, from: run(["net", "--print-privilege", "--json"]))
    }

    private func runAsRoot(_ arguments: [String]) async throws -> EngineRun {
        let line = ([sh(executable.path)] + arguments).joined(separator: " ") + " || true"
        let literal = line
            .replacingOccurrences(of: "\\", with: "\\\\")
            .replacingOccurrences(of: "\"", with: "\\\"")
        return try await run(
            executable: URL(fileURLWithPath: "/usr/bin/osascript"),
            ["-e", "do shell script \"\(literal)\" with administrator privileges"]
        )
    }

    private func sh(_ value: String) -> String {
        "'" + value.replacingOccurrences(of: "'", with: "'\\''") + "'"
    }

    private struct SchemaEnvelope: Decodable {
        let schemaVersion: Int?
    }

    private func decode<T: Decodable>(_ type: T.Type, from result: EngineRun) throws -> T {
        if let envelope = try? JSONDecoder().decode(SchemaEnvelope.self, from: result.data),
           let version = envelope.schemaVersion,
           !EngineContract.isSupported(version) {
            throw DustlessError.unreadableOutput(
                "the engine speaks schema version \(version), this app understands \(EngineContract.currentSchemaVersion)"
            )
        }
        do {
            return try JSONDecoder().decode(type, from: result.data)
        } catch {
            if result.status == 0 {
                let reason = result.stderr.trimmingCharacters(in: .whitespacesAndNewlines)
                throw DustlessError.unreadableOutput(reason.isEmpty ? String(describing: error) : reason)
            }
            if let message = Self.engineMessage(in: result.data) {
                throw DustlessError.exited(status: result.status, stderr: message)
            }
            throw DustlessError.exited(status: result.status, stderr: result.stderr)
        }
    }

    private struct EngineRefusal: Decodable {
        let error: String
    }

    private static func engineMessage(in data: Data) -> String? {
        guard let refusal = try? JSONDecoder().decode(EngineRefusal.self, from: data) else { return nil }
        let message = refusal.error.trimmingCharacters(in: .whitespacesAndNewlines)
        return message.isEmpty ? nil : message
    }

    private func run(_ arguments: [String]) async throws -> EngineRun {
        try await run(executable: executable, arguments)
    }

    private func run(executable tool: URL, _ arguments: [String]) async throws -> EngineRun {
        try await launcher.launch(executable: tool, arguments: arguments, timeout: timeout)
    }
}
