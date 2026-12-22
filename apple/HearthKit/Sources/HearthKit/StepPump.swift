// The core's transfer steps handed to the platform's background transfer
// (a background URLSession in the app; the share extension's session with
// the shared container), and its answers handed back.
//
// The pump holds no state of its own: which steps are out lives in the
// core's store (shared by the app and its extensions), and the task's
// description carries the step's id, so an answer that arrives in
// another run of the app, or in the app for a task the share extension
// started, is applied to the right transfer.

import Foundation
import HearthCore
#if canImport(FoundationNetworking)
// URLRequest on Linux.
import FoundationNetworking
#endif

/// What sends a step: one upload or download task each (the app's
/// background URLSession; a fake in tests).
public protocol StepSender: AnyObject, Sendable {
    /// Starts a task for the step. Its `description` must be the step's id,
    /// so its answer finds it.
    func send(_ step: StepRequest)
    /// The steps' ids of the tasks still under way (to find lost steps).
    func running() async -> Set<String>
    /// The steps' ids of the tasks under way that have moved no byte yet:
    /// waiting for the system (which may hold a task made while the app
    /// was in the background for hours), or for their start time.
    func idle() async -> Set<String>
    /// Cancels the tasks of these steps (taken back by the core); their
    /// ends are not answers.
    func cancel(_ steps: Set<String>) async
}

/// One step as a request the platform sends.
public struct StepRequest: Sendable, Equatable {
    /// The step's id (the task's description).
    public let step: String
    public let request: URLRequest
    /// Sent as the body (an upload task); nil: a download task.
    public let bodyFile: URL?
    /// Where a download's bytes go (a 2xx answer only).
    public let saveTo: URL?
    /// Not started before this: a step tried again after Hearth or the
    /// network failed (the session starts it by itself then); nil: now.
    public let beginAt: Date?

    /// The core's step as a request.
    public init?(_ s: TransferStep) {
        guard let url = URL(string: s.url) else { return nil }
        var r = URLRequest(url: url)
        r.httpMethod = s.method
        for h in s.headers { r.setValue(h.value, forHTTPHeaderField: h.name) }
        step = s.step
        request = r
        bodyFile = s.bodyFile.isEmpty ? nil : URL(fileURLWithPath: s.bodyFile)
        saveTo = s.saveTo.isEmpty ? nil : URL(fileURLWithPath: s.saveTo)
        beginAt = s.beginAtMs > 0 ? Date(timeIntervalSince1970: Double(s.beginAtMs) / 1000) : nil
    }
}

/// Moves the core's steps to the sender and its answers back.
public final class StepPump: Sendable {
    /// Steps out at once: a large upload's chunks several at a time (the
    /// core gives up to four of one upload) beside another transfer, few
    /// enough that a session does not hold a whole queue it may run in any
    /// order. Each chunk out is a 10 MiB file of its own.
    public static let window: UInt32 = 8

    private let core: any HearthProtocol
    private let sender: any StepSender
    private let front = FrontFlag()

    public init(core: any HearthProtocol, sender: any StepSender) {
        self.core = core
        self.sender = sender
    }

    /// The app is in front (true) or behind. In front nothing is handed
    /// to the sender: the core sends every transfer itself, at once. A
    /// task handed to a background session is started when the system
    /// chooses, and one made while the app is behind at its discretion
    /// (Apple's isDiscretionary): uploads sat at "Zero KB" with the app
    /// open while their steps waited there (Maintainer, 2026-12-11). The
    /// share extension's pump is never in front: its sheet closes.
    public func setInFront(_ inFront: Bool) {
        front.set(inFront)
    }

    /// Hands due steps to the sender (as many as free places in the
    /// window); nothing while the app is in front.
    public func pump() async {
        guard !front.get() else { return }
        let out = (try? core.transferStepsOut().count) ?? 0
        let free = Int(Self.window) - out
        guard free > 0, let steps = try? core.nextTransferSteps(max: UInt32(free)) else { return }
        for s in steps {
            if let r = StepRequest(s) {
                sender.send(r)
            } else {
                // A step that cannot be sent: back to the queue as a failure.
                try? core.transferStepDone(step: s.step, status: 0, headers: [], body: Data())
            }
        }
    }

    /// A task ended: `status` 0 when there was no answer (no network). For
    /// a download, `downloaded` is where the system put the bytes: moved to
    /// the step's file before the core is told. Then the next steps go.
    public func finished(step: String, status: Int, headers: [String: String], body: Data,
                         downloaded: URL?, saveTo: URL?) async {
        if let downloaded, let saveTo, (200..<300).contains(status) {
            try? FileManager.default.removeItem(at: saveTo)
            do {
                try FileManager.default.moveItem(at: downloaded, to: saveTo)
            } catch {
                try? core.transferStepDone(step: step, status: 0, headers: [], body: Data())
                await pump()
                return
            }
        }
        let hs = headers.map { Header(name: $0.key, value: $0.value) }
        try? core.transferStepDone(step: step, status: UInt16(clamping: status), headers: hs, body: body)
        await pump()
    }

    /// A task's bytes sent so far: the transfer's progress (the core adds
    /// what Hearth confirmed and tells the app).
    public func sent(step: String, bytes: Int64) {
        try? core.transferStepProgress(step: step, sent: bytes)
    }

    /// The app comes to the front (and at launch): every step out that
    /// is not moving goes back to the core, which sends it itself while
    /// the app is in front. Lost steps (the app was reinstalled, the
    /// session reset: no task of any sender has them) and idle ones (a
    /// task the system has not started, which would otherwise hold its
    /// transfer and show it at nought for as long as the system waits;
    /// Maintainer's 20.8 MB upload, 2026-12-11) alike; idle tasks are
    /// cancelled after the core took their steps back, so their ends are
    /// never applied. `others` are the process's other senders (the app's
    /// copy of the share extension's session): a step running in one of
    /// them is not lost. Nothing is handed out here: in front, the core
    /// sends.
    public func reconcile(alongside others: [any StepSender] = []) async {
        // The steps out first: one handed out after this is not judged.
        let out = (try? core.transferStepsOut()) ?? []
        guard !out.isEmpty else { return }
        let senders: [any StepSender] = [sender] + others
        var running = Set<String>()
        var idle = Set<String>()
        for s in senders {
            running.formUnion(await s.running())
            idle.formUnion(await s.idle())
        }
        let back = out.filter { !running.contains($0) || idle.contains($0) }
        guard !back.isEmpty else { return }
        try? core.transferStepsLost(steps: back)
        for s in senders { await s.cancel(Set(back)) }
    }

    /// Ends the tasks whose steps the core no longer has out: the person
    /// stopped their transfer, and a task let run on would still put the
    /// file on Hearth. The tasks are read before the core's steps, which
    /// are recorded before their tasks are made: a step handed out
    /// meanwhile is never taken for a stopped one.
    public func withdraw(alongside others: [any StepSender] = []) async {
        for s in [sender] + others {
            let running = await s.running()
            guard !running.isEmpty, let out = try? core.transferStepsOut() else { continue }
            let stopped = running.subtracting(out)
            if !stopped.isEmpty { await s.cancel(stopped) }
        }
    }
}

/// Whether the app is in front, read and set from any thread.
private final class FrontFlag: @unchecked Sendable {
    private let lock = NSLock()
    private var value = false

    func get() -> Bool { lock.withLock { value } }
    func set(_ v: Bool) { lock.withLock { value = v } }
}
