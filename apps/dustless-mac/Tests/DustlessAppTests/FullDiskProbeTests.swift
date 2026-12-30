import Foundation
import Testing
@testable import DustlessApp

@Suite("full disk probe")
struct FullDiskProbeTests {
    private func probe(_ outcomes: [String: FullDiskProbe.Attempt]) -> FullDiskProbe {
        FullDiskProbe { path in
            for (suffix, attempt) in outcomes where path.hasSuffix(suffix) { return attempt }
            return .failed(ENOENT)
        }
    }

    @Test func anOpenedFileMeansGranted() {
        let result = probe(["TCC.db": .opened]).run(home: "/h")
        #expect(result == .granted)
    }

    @Test func permissionErrorsMeanDenied() {
        #expect(probe(["TCC.db": .failed(EPERM)]).run(home: "/h") == .denied)
        #expect(probe(["TCC.db": .failed(EACCES)]).run(home: "/h") == .denied)
    }

    @Test func noProbeFileOrOtherErrorsAreUnknownNeverGranted() {
        #expect(probe([:]).run(home: "/h") == .unknown)
        #expect(probe(["TCC.db": .failed(EIO)]).run(home: "/h") == .unknown)
    }

    @Test func aMissingFirstFileFallsThroughToTheNext() {
        #expect(probe(["Bookmarks.plist": .opened]).run(home: "/h") == .granted)
        #expect(probe(["Bookmarks.plist": .failed(EPERM)]).run(home: "/h") == .denied)
        #expect(probe(["com.apple.stocks": .failed(EPERM)]).run(home: "/h") == .denied)
    }

    @Test @MainActor func theStoreKeepsTheLatestProbeResult() {
        let store = ScanStore(probe: probe(["TCC.db": .failed(EPERM)]))
        #expect(store.fullDiskAccess == .unknown)
        store.refreshFullDiskAccess()
        #expect(store.fullDiskAccess == .denied)
    }

    @Test func theLiveProbeReturnsAnAnswerForThisHost() {
        let result = FullDiskProbe.live.run()
        #expect([FullDiskAccess.granted, .denied, .unknown].contains(result))
    }
}
