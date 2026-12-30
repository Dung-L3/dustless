import Foundation
import Testing
@testable import DustlessApp

struct RunningAppProbeTests {
    private let path = "/Applications/Toy.app"

    private func source(_ sightings: [RunningAppIdentity.Sighting]) -> RunningAppIdentity.Source {
        { sightings }
    }

    private func sighting(
        pid: pid_t = 4242,
        bundle: String? = nil,
        executable: String? = nil
    ) -> RunningAppIdentity.Sighting {
        .init(pid: pid, bundlePath: bundle, executablePath: executable)
    }

    @Test func bothEmptyAllowsUninstall() {
        let sources = [source([]), source([])]
        #expect(!RunningAppIdentity.isRunning(appPath: path, sources: sources, alive: { _ in true }))
    }

    @Test func firstSourceAloneBlocks() {
        let sources = [source([sighting(bundle: path)]), source([])]
        #expect(RunningAppIdentity.isRunning(appPath: path, sources: sources, alive: { _ in true }))
    }

    @Test func secondSourceAloneBlocks() {
        let sources = [source([]), source([sighting(bundle: path)])]
        #expect(RunningAppIdentity.isRunning(appPath: path, sources: sources, alive: { _ in true }))
    }

    @Test func executablePathInsideBundleBlocks() {
        let exe = path + "/Contents/MacOS/Toy"
        let sources = [source([sighting(executable: exe)])]
        #expect(RunningAppIdentity.isRunning(appPath: path, sources: sources, alive: { _ in true }))
    }

    @Test func otherAppDoesNotBlock() {
        let other = sighting(bundle: "/Applications/Other.app", executable: "/Applications/Toy.app.old/Contents/MacOS/Toy")
        #expect(!RunningAppIdentity.isRunning(appPath: path, sources: [source([other])], alive: { _ in true }))
    }

    @Test func matchingPidThatIsAliveBlocks() {
        let mine = sighting(pid: getpid(), bundle: path)
        #expect(RunningAppIdentity.isRunning(appPath: path, sources: [source([mine])]))
    }

    @Test func matchingPidThatIsGoneDoesNotBlock() {
        let child = Process()
        child.executableURL = URL(fileURLWithPath: "/usr/bin/true")
        try? child.run()
        child.waitUntilExit()
        let gone = sighting(pid: child.processIdentifier, bundle: path)
        #expect(!RunningAppIdentity.isRunning(appPath: path, sources: [source([gone])]))
    }
}
