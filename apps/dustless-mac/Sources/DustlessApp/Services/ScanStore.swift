import DustlessKit
import Foundation
import SwiftUI

@MainActor
final class ScanStore: ObservableObject {
    enum Phase: Equatable {
        case idle
        case resolvingEngine
        case scanning
        case ready
    }

    enum LoadPhase: Equatable {
        case idle
        case loading
        case loaded
        case failed
    }

    struct Preview {
        var report: ScanReport?
        var scannedAt: Date?
        var lastApply: ApplyReport?
        var memoryReport: MemoryReport?
        var diskSpace: DiskSpace?
        var startupVolume: StartupVolume?
        var storageVolumes: [VolumeInfo] = []
        var storageApps: [InstalledApp] = []
        var storageLargeFiles: [LargeFile] = []
        var selected: Set<String> = []
        var engineError: L10nText?
        var scanPermission: ScanPermission = .none
        var fullDiskAccess: FullDiskAccess = .unknown
    }

    struct SelectionChange {
        let before: Int
        let kept: Int
    }

    @Published private(set) var phase: Phase = .idle
    @Published private(set) var report: ScanReport?
    @Published private(set) var scannedAt: Date?
    @Published private(set) var lastApply: ApplyReport?
    @Published private(set) var memoryReport: MemoryReport?
    @Published private(set) var diskSpace: DiskSpace?
    @Published private(set) var startupVolume: StartupVolume?
    @Published private(set) var engineError: L10nText?
    @Published private(set) var busyMessage: L10nText?
    @Published private(set) var scanPermission: ScanPermission = .none
    @Published private(set) var fullDiskAccess: FullDiskAccess = .unknown
    @Published var showingConfirmation = false
    @Published var showingCleanupResult = false
    @Published var selection: Set<String> = []
    @Published var tierTab: TierTab = .safe
    @Published var findingsQuery = ""
    @Published private(set) var skipFailures: [String: L10nText] = [:]
    @Published private(set) var skipping: Set<String> = []
    @Published var sizeFilter: SizeFilter = .any

    @Published private(set) var memoryPhase: LoadPhase = .idle
    private(set) var memoryLoadedAt: Date?
    @Published private(set) var memoryError: L10nText?
    @Published private(set) var storagePhase: LoadPhase = .idle
    @Published private(set) var storageError: L10nText?

    @Published private(set) var storageVolumes: [VolumeInfo] = []
    @Published private(set) var storageApps: [InstalledApp] = []
    @Published private(set) var storageLargeFiles: [LargeFile] = []
    @Published private(set) var isLoadingStorageApps = false
    @Published private(set) var isLoadingStorageFiles = false
    private var isLoadingStorageVolumes = false
    @Published private(set) var storageAppsError: L10nText?
    @Published private(set) var storageFilesError: L10nText?
    @Published private(set) var selectionChange: SelectionChange?
    private(set) var storageVolumesLoadedAt: Date?
    private(set) var storageAppsLoadedAt: Date?
    private(set) var storageFilesLoadedAt: Date?

    private var cli: DustlessCLI?
    private let probe: FullDiskProbe
    private var permissionWaitTask: Task<Void, Never>?
    private var memoryRefreshQueued = false
    private var storageAppsRefreshQueued = false

    init(preview: Preview? = nil, probe: FullDiskProbe = .live) {
        self.probe = probe
        guard let preview else { return }
        report = preview.report
        scannedAt = preview.scannedAt
        lastApply = preview.lastApply
        memoryReport = preview.memoryReport
        diskSpace = preview.diskSpace
        startupVolume = preview.startupVolume
        storageVolumes = preview.storageVolumes
        storageApps = preview.storageApps
        storageLargeFiles = preview.storageLargeFiles
        selection = preview.selected
        engineError = preview.engineError
        scanPermission = preview.scanPermission
        fullDiskAccess = preview.fullDiskAccess
        phase = preview.report == nil ? .idle : .ready
        memoryPhase = preview.memoryReport == nil ? .idle : .loaded
        storagePhase = .loaded
        memoryLoadedAt = preview.memoryReport == nil ? nil : Date()
        storageVolumesLoadedAt = preview.storageVolumes.isEmpty ? nil : Date()
        storageAppsLoadedAt = preview.storageApps.isEmpty ? nil : Date()
        storageFilesLoadedAt = preview.storageLargeFiles.isEmpty ? nil : Date()
    }

    var canClean: Bool {
        guard report != nil, phase == .ready else { return false }
        return !selectedFindings.isEmpty
    }

    var isBusy: Bool { phase == .scanning || phase == .resolvingEngine }

    var safeCleanFindings: [Finding] {
        guard let report else { return [] }
        return report.quickCleanFindings()
    }

    var safeCleanBytes: UInt64 {
        safeCleanFindings.reduce(0) { $0 + $1.bytes }
    }

    func selectQuickClean() {
        guard report != nil, phase == .ready else { return }
        selection.formUnion(safeCleanFindings.map(\.id))
    }

    var selectedFindings: [Finding] {
        guard let report else { return [] }
        return report.deletable.filter { selection.contains($0.id) }
    }

    var selectedBytes: UInt64 {
        selectedFindings.reduce(0) { $0 + $1.bytes }
    }

    var selectedLockedCount: Int {
        guard let report else { return 0 }
        return report.locked.count
    }

    func rescan() async {
        defer { refreshFullDiskAccess() }
        guard phase != .scanning && phase != .resolvingEngine else { return }
        phase = .resolvingEngine
        engineError = nil
        scanPermission = .none
        permissionWaitTask?.cancel()
        busyMessage = L10nText("busyLocating")
        do {
            let cli = try DustlessCLI.resolve()
            self.cli = cli
            phase = .scanning
            busyMessage = L10nText("busyScanning")
            schedulePermissionWait()
            let report = try await cli.scan()
            permissionWaitTask?.cancel()
            apply(report, keepsApply: false)
            scanPermission = report.unscannableSummary.noAccess > 0 ? .required : .none
            busyMessage = nil
            phase = .ready
        } catch {
            permissionWaitTask?.cancel()
            if report == nil { cli = nil }
            engineError = Self.describe(error)
            busyMessage = nil
            phase = report == nil ? .idle : .ready
        }
    }

    func refreshFullDiskAccess() {
        fullDiskAccess = probe.run()
    }

    func dismissPermissionNotice() {
        if scanPermission == .required { scanPermission = .none }
    }

    private func schedulePermissionWait() {
        permissionWaitTask?.cancel()
        permissionWaitTask = Task { [weak self] in
            try? await Task.sleep(nanoseconds: 5_000_000_000)
            guard !Task.isCancelled, let self, self.phase == .scanning else { return }
            self.scanPermission = .waiting
        }
    }

    private func apply(_ report: ScanReport, keepsApply: Bool) {
        let before = selection
        let kept = before.intersection(Set(report.deletable.map(\.id)))
        self.report = report
        self.scannedAt = Date()
        skipFailures = [:]
        startupVolume = StartupVolume.read()
        selection = kept
        if keepsApply {
            selectionChange = nil
        } else {
            selectionChange = kept.count == before.count
                ? nil
                : SelectionChange(before: before.count, kept: kept.count)
        }
        if !keepsApply {
            lastApply = nil
            showingCleanupResult = false
        }
    }

    func dismissEngineError() { engineError = nil }

    func skip(_ finding: Finding, animation: Animation?) async {
        guard !skipping.contains(finding.id) else { return }
        skipping.insert(finding.id)
        defer { skipping.remove(finding.id) }
        skipFailures[finding.id] = nil
        do {
            let cli = try self.cli ?? DustlessCLI.resolve()
            let change = try await cli.ignoreAdd(ruleId: finding.ruleId, path: finding.path)
            let entry = IgnoreEntry(ruleId: change.entry.ruleId, path: change.entry.path, desc: finding.desc)
            IgnoreControl.shared.didAdd(entry)
            guard let current = report else { return }
            let updated = current.skipping(entry)
            let gone = Set(current.findings.map(\.id)).subtracting(updated.findings.map(\.id))
            withAnimation(animation) {
                report = updated
                selection.subtract(gone)
            }
        } catch {
            skipFailures[finding.id] = Self.describe(error)
        }
    }

    func clean() async {
        guard phase == .ready else { return }
        let selected = selectedFindings
        guard let cli, !selected.isEmpty else { return }
        showingConfirmation = false
        phase = .scanning
        busyMessage = L10nText("busyDeleting", ["n": "\(selected.count)"])
        do {
            let result = try await cli.apply(only: selected.map(\.path))
            lastApply = result
            showingCleanupResult = true
            let fresh = try await cli.scan()
            apply(fresh, keepsApply: true)
            busyMessage = nil
            phase = .ready
        } catch {
            engineError = Self.describe(error)
            busyMessage = nil
            phase = report == nil ? .idle : .ready
        }
    }

    func toggle(_ finding: Finding) {
        guard finding.isDeletableByEngine else { return }
        if selection.contains(finding.id) {
            selection.remove(finding.id)
        } else {
            selection.insert(finding.id)
        }
    }

    func setGroup(_ findings: [Finding], selected: Bool) {
        let ids = findings.filter(\.isDeletableByEngine).map(\.id)
        if selected {
            selection.formUnion(ids)
        } else {
            selection.subtract(ids)
        }
    }

    var cleanupFilter: CleanupFilter {
        CleanupFilter(query: findingsQuery, size: sizeFilter)
    }

    func clearFilters() {
        findingsQuery = ""
        sizeFilter = .any
    }

    func selectAll(in tab: TierTab, filter: CleanupFilter = CleanupFilter(), lang: Lang = .en) {
        guard let report else { return }
        let visible = filter.apply(tab.findings(in: report), lang: lang)
        selection.formUnion(visible.filter(\.isDeletableByEngine).map(\.id))
    }

    func selectNone(in tab: TierTab, filter: CleanupFilter = CleanupFilter(), lang: Lang = .en) {
        guard let report else { return }
        let visible = filter.apply(tab.findings(in: report), lang: lang)
        selection.subtract(visible.filter(\.isDeletableByEngine).map(\.id))
    }

    func fetchMemory() async {
        if memoryPhase == .loading {
            memoryRefreshQueued = true
            return
        }
        memoryPhase = .loading
        repeat {
            memoryRefreshQueued = false
            memoryError = nil
            do {
                let cli = try DustlessCLI.resolve()
                let report = try await cli.ram()
                self.memoryReport = report
                memoryLoadedAt = Date()
                memoryPhase = .loaded
            } catch {
                memoryError = Self.describe(error)
                memoryPhase = memoryReport == nil ? .failed : .loaded
            }
        } while memoryRefreshQueued
    }

    func dismissMemoryError() {
        memoryError = nil
    }

    func ensureMemory(maxAge: TimeInterval = 45) async {
        if let at = memoryLoadedAt, memoryReport != nil, Date().timeIntervalSince(at) < maxAge { return }
        await fetchMemory()
    }

    func fetchStorage() async {
        guard storagePhase != .loading else { return }
        storagePhase = .loading
        storageError = nil
        startupVolume = StartupVolume.read()
        do {
            _ = try DustlessCLI.resolve()
            let space = DiskSpace.homeVolume()
            self.diskSpace = space
            storagePhase = .loaded
        } catch {
            diskSpace = nil
            storageError = Self.describe(error)
            storagePhase = .failed
        }
    }

    func ensureStorageVolumes(maxAge: TimeInterval = 45) async {
        if let at = storageVolumesLoadedAt, Date().timeIntervalSince(at) < maxAge { return }
        await fetchStorageVolumes()
    }

    func ensureStorageApps(maxAge: TimeInterval = 45) async {
        if let at = storageAppsLoadedAt, Date().timeIntervalSince(at) < maxAge { return }
        await fetchStorageApps()
    }

    func ensureStorageFiles(maxAge: TimeInterval = 45) async {
        if let at = storageFilesLoadedAt, Date().timeIntervalSince(at) < maxAge { return }
        await fetchStorageFiles()
    }

    func fetchStorageVolumes() async {
        guard !isLoadingStorageVolumes else { return }
        isLoadingStorageVolumes = true
        storageVolumes = await Task.detached { Self.readVolumes() }.value
        storageVolumesLoadedAt = Date()
        isLoadingStorageVolumes = false
    }

    private nonisolated static func readVolumes() -> [VolumeInfo] {
        let keys: [URLResourceKey] = [.volumeNameKey, .volumeTotalCapacityKey, .volumeAvailableCapacityKey]
        let urls = FileManager.default.mountedVolumeURLs(includingResourceValuesForKeys: keys, options: [.skipHiddenVolumes]) ?? []
        var result: [VolumeInfo] = []
        for url in urls {
            do {
                let values = try url.resourceValues(forKeys: Set(keys))
                guard let total = values.volumeTotalCapacity,
                      let available = values.volumeAvailableCapacity,
                      total > 0, available >= 0 else { continue }
                let totalU = UInt64(total)
                let availableU = UInt64(available)
                let used = totalU - availableU
                let name = values.volumeName ?? url.lastPathComponent
                result.append(VolumeInfo(name: name, total: totalU, used: used, free: availableU))
            } catch {
                continue
            }
        }
        return result
    }

    func fetchStorageApps() async {
        if isLoadingStorageApps {
            storageAppsRefreshQueued = true
            return
        }
        isLoadingStorageApps = true
        repeat {
            storageAppsRefreshQueued = false
            storageAppsError = nil
            do {
                let cli = try DustlessCLI.resolve()
                let fetched = try await cli.apps()
                storageApps = fetched.sorted { $0.bytes > $1.bytes }
                storageAppsLoadedAt = Date()
            } catch {
                storageAppsError = Self.describe(error)
            }
        } while storageAppsRefreshQueued
        isLoadingStorageApps = false
    }

    func fetchStorageFiles() async {
        guard !isLoadingStorageFiles else { return }
        isLoadingStorageFiles = true
        storageFilesError = nil
        do {
            let cli = try DustlessCLI.resolve()
            storageLargeFiles = try await cli.largefiles()
            storageFilesLoadedAt = Date()
        } catch {
            storageFilesError = Self.describe(error)
        }
        isLoadingStorageFiles = false
    }

    func removeStorageApp(atPath path: String) {
        storageApps.removeAll { $0.path == path }
    }

    func removeStorageFile(atPath path: String) {
        storageLargeFiles.removeAll { $0.path == path }
    }

    enum ScanPermission: Equatable {
        case none
        case waiting
        case required
    }

    static func describe(_ error: Error) -> L10nText {
        if let error = error as? DustlessError { return error.localized }
        if let error = error as? BinaryLocationError { return describe(error) }
        return L10nText("errGeneric", ["detail": error.localizedDescription])
    }

    static func describe(_ error: BinaryLocationError) -> L10nText {
        switch error {
        case .notFound, .notExecutable:
            return error.localized
        case .notAnEngine(let url, let reason):
            if reason.contains("regular file") { return L10nText("errNotARegularFile", ["path": url.path]) }
            if reason.contains("executable program") { return L10nText("errNotAnExecutable", ["path": url.path]) }
            return L10nText("errNotAnEngine", ["path": url.path])
        }
    }
}