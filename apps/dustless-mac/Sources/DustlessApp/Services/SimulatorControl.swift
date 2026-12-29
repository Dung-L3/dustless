import Combine
import DustlessKit
import Foundation

enum SimulatorCardState: Equatable {
    case hidden
    case measuring
    case devices(count: Int, bytes: UInt64, partial: Bool)
    case unsupported
    case unavailable
    case failed(L10nText)
}

@MainActor
final class SimulatorControl: ObservableObject {
    @Published private(set) var phase: ScanStore.LoadPhase
    @Published private(set) var report: SimulatorReport?
    @Published private(set) var error: L10nText?
    @Published private(set) var actionError: L10nText?
    @Published private(set) var isDeleting = false
    @Published private(set) var result: SimulatorDeletion?
    @Published var showingSheet = false

    init(report: SimulatorReport? = nil, result: SimulatorDeletion? = nil, error: L10nText? = nil, phase: ScanStore.LoadPhase? = nil) {
        self.report = report
        self.result = result
        self.error = error
        self.phase = phase ?? (report == nil ? .idle : .loaded)
    }

    var cardState: SimulatorCardState {
        if let error { return .failed(error) }
        guard let report else { return .measuring }
        switch report.status {
        case .ok:
            guard !report.devices.isEmpty else { return .hidden }
            return .devices(count: report.devices.count, bytes: report.totalBytes, partial: report.hasUnmeasuredDevice)
        case .unsupported: return .unsupported
        case .unavailable: return .unavailable
        case .error: return .failed(L10nText("simStatusError", ["detail": report.message ?? ""]))
        }
    }

    var canReview: Bool {
        guard case .devices = cardState else { return false }
        return !isDeleting
    }

    func load() async {
        guard phase != .loading, !isDeleting else { return }
        phase = .loading
        do {
            report = try await DustlessCLI.resolve().simulators()
            error = nil
            phase = .loaded
        } catch {
            report = nil
            self.error = ScanStore.describe(error)
            phase = .failed
        }
    }

    func deleteUnavailable() async {
        guard !isDeleting else { return }
        isDeleting = true
        actionError = nil
        defer { isDeleting = false }
        do {
            let finished = try await DustlessCLI.resolve().deleteUnavailableSimulators()
            report = finished
            error = nil
            phase = .loaded
            result = finished.deletion ?? SimulatorDeletion(
                status: .failed,
                reason: nil,
                detail: finished.message ?? "",
                outcomes: [],
                freedBytes: 0
            )
        } catch {
            actionError = ScanStore.describe(error)
        }
    }

    func present() {
        guard canReview else { return }
        result = nil
        actionError = nil
        showingSheet = true
    }

    func dismiss() {
        guard !isDeleting else { return }
        showingSheet = false
        result = nil
        actionError = nil
    }
}
