// A chat's picture that could not be fetched: when it is asked for again,
// and what is never asked again or taken away.

import Foundation
import HearthCore
import Testing
@testable import TalkKit

/// Holds a fetch until the test lets it go, whatever becomes of its task
/// (the core's calls do not end with the task that made them).
@MainActor
private final class Gate {
    var held: CheckedContinuation<Void, Never>?
}

@MainActor
struct PictureLoadTests {
    private let here = URL(fileURLWithPath: "/photo.jpg")
    private func refusal(_ status: UInt16) -> CoreError { .Refused(status: status, code: "x", message: "x") }

    @Test func thePausesGrowAndEndForWhatWaitingDoesNotMend() {
        func pauses(_ error: any Error) -> [Duration?] { (0..<8).map { PictureRetry.pause(after: error, tries: $0) } }
        let growing: [Duration?] = [1, 2, 4, 8, 15, 30].map { .seconds($0) }
        let forever = growing + [.seconds(30), .seconds(30)]
        for error in [CoreError.Offline, refusal(500), refusal(503), refusal(429), refusal(408)] { #expect(pauses(error) == forever) }
        for error in [CoreError.Internal(message: "could not be opened") as any Error, URLError(.unknown)] {
            #expect(pauses(error) == growing + [nil, nil])
        }
        let no: [Duration?] = Array(repeating: nil, count: 8)
        for error in [refusal(404), refusal(403), refusal(410), .SignedOut, .Wiped] { #expect(pauses(error) == no) }
    }

    @Test func aPictureIsAskedForUntilItIsHere() async {
        let load = PictureLoad()
        var asked = 0
        var slept: [Duration] = []
        await load.run("a", sleep: { slept.append($0) }) {
            asked += 1
            if asked < 9 { throw CoreError.Offline }
            return here
        }
        #expect(load.file(of: "a") == here)
        #expect(slept == [1, 2, 4, 8, 15, 30, 30, 30].map { .seconds($0) })
        // The connection back, the view shown anew: it is here already.
        await load.run("a") { throw CoreError.Offline }
        #expect(load.file(of: "a") == here)
    }

    @Test func aRefusalIsNotAskedAgainUntilTheMessageIsSent() async {
        let load = PictureLoad()
        var asked = 0
        for _ in 0..<2 {
            await load.run("a", sent: false, sleep: { _ in Issue.record("no pause") }) {
                asked += 1
                throw refusal(404)
            }
        }
        #expect(asked == 1 && load.file(of: "a") == nil)
        await load.run("a", sent: true) { here }
        #expect(load.file(of: "a") == here)
    }

    /// Off the screen in a pause, then shown again (or the connection
    /// back): asked for at once.
    @Test func theViewsTaskEndsTheAskingAndStartsItAnew() async {
        let load = PictureLoad()
        var asked = 0
        await load.run("a", sleep: { _ in throw CancellationError() }) {
            asked += 1
            throw CoreError.Offline
        }
        #expect(asked == 1)
        await load.run("a") { here }
        #expect(load.file(of: "a") == here)
    }

    /// Two askings at once (the message numbered while the first is still
    /// out): the older one's late failure takes nothing away.
    @Test(.timeLimit(.minutes(1))) func aLateFailureTakesNothingAway() async {
        let load = PictureLoad()
        let gate = Gate()
        let old = Task {
            await load.run("a", sent: false) {
                await withCheckedContinuation { gate.held = $0 }
                throw refusal(404)
            }
        }
        while gate.held == nil { await Task.yield() }
        old.cancel()
        await load.run("a", sent: true) { here }
        gate.held?.resume()
        await old.value
        #expect(load.file(of: "a") == here)
    }

    /// A cell used again for another message never shows the one before.
    @Test func anotherPictureStartsEmpty() async {
        let load = PictureLoad()
        await load.run("a") { here }
        #expect(load.file(of: "b") == nil)
        await load.run("b") { throw refusal(404) }
        #expect(load.file(of: "b") == nil && load.file(of: "a") == nil)
    }
}
