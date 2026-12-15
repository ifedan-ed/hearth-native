// The core's transfer steps sent by a background URLSession: the system
// sends them while the app is suspended or closed, and wakes the app with
// the answers. Used by the app (its own session, and the share
// extension's, to collect the answers of what the sheet started) and by
// the share extension (a session with the App Group's container, so its
// uploads go on after the sheet closes).
//
// One object per session identifier per process (``named(_:group:)``): a
// second URLSession with a background identifier already in use in the
// process is not a session the system runs (its tasks may never start).
// A share extension's process is kept for the next share, and the app
// makes a new TransferRunner when it starts over (another server, a
// sign-in), so both ask for the one they have.

import Foundation
import HearthCore
import HearthKit
import os

final class BackgroundTransfers: NSObject, StepSender, URLSessionDataDelegate, URLSessionDownloadDelegate, @unchecked Sendable {
    /// The app's session.
    static let appSession = "com.danvics.hearth.transfers"
    /// The share extension's session (the app reconnects to it for the
    /// answers that come after the sheet closed).
    static let shareSession = "com.danvics.hearth.share"

    private static let log = Logger(subsystem: "com.danvics.hearth", category: "transfers")
    let identifier: String
    private var session: URLSession!
    // Guards the fields below: the session's delegate queue and the
    // callers' threads.
    private let lock = NSLock()
    private var pump: StepPump?
    /// Each upload task's answer body, as it arrives.
    private var bodies: [Int: Data] = [:]
    /// A download task's non-2xx body (Hearth's refusal, read from the file).
    private var refusals: [Int: Data] = [:]
    /// The system's "all events delivered" handler, for a wake-up.
    private var eventsDone: (() -> Void)?
    /// Tasks cancelled because their steps were taken back
    /// (``cancel(_:)``): their end is not an answer to tell the core.
    private var takenBack: Set<Int> = []

    /// The sessions made in this process, by identifier.
    private static let made = OSAllocatedUnfairLock(initialState: [String: BackgroundTransfers]())

    /// The process's session of `identifier`, made the first time; `group`
    /// shares its container with the app (the share extension's, whose own
    /// container goes with it).
    static func named(_ identifier: String, group: String? = nil) -> BackgroundTransfers {
        made.withLock { all in
            if let s = all[identifier] { return s }
            let s = BackgroundTransfers(identifier: identifier, group: group)
            all[identifier] = s
            return s
        }
    }

    private init(identifier: String, group: String?) {
        self.identifier = identifier
        super.init()
        let c = URLSessionConfiguration.background(withIdentifier: identifier)
        c.sessionSendsLaunchEvents = true
        // Sent as soon as possible, not when the system finds it convenient:
        // the person is waiting for these.
        c.isDiscretionary = false
        c.sharedContainerIdentifier = group
        c.httpMaximumConnectionsPerHost = Int(StepPump.window)
        session = URLSession(configuration: c, delegate: self, delegateQueue: nil)
    }

    /// The pump whose answers this session delivers.
    func attach(_ pump: StepPump) {
        lock.withLock { self.pump = pump }
    }

    /// The system woke the app for this session's events.
    func wokeForEvents(_ done: @escaping () -> Void) {
        lock.withLock { eventsDone = done }
    }

    // MARK: StepSender

    func send(_ step: StepRequest) {
        let task: URLSessionTask
        if let body = step.bodyFile {
            task = session.uploadTask(with: step.request, fromFile: body)
        } else {
            task = session.downloadTask(with: step.request)
        }
        // The step's id and, for a download, where its bytes go: carried
        // by the task itself, so an answer in another run of the app finds
        // both.
        task.taskDescription = Self.describe(step: step.step, saveTo: step.saveTo)
        // A step tried again (Hearth restarting, the network gone) starts
        // when its wait is over, by the system, with the app closed too.
        if let at = step.beginAt { task.earliestBeginDate = at }
        #if HEARTH_TEST_SEAMS
        // UI tests: the first upload's task never starts (as the system may
        // hold a task made while the app is in the background), so the
        // app's taking it back when it comes to the front is seen
        // (testStalledUploadRecovers).
        if step.bodyFile != nil, ProcessInfo.processInfo.environment["HEARTH_TEST_TRANSFERS"] == "stall-once",
           Self.stalled.withLock({ done in defer { done = true }; return !done }) {
            task.earliestBeginDate = .distantFuture
        }
        #endif
        task.resume()
    }

    #if HEARTH_TEST_SEAMS
    private static let stalled = OSAllocatedUnfairLock(initialState: false)
    #endif

    func running() async -> Set<String> {
        await steps(of: session.allTasks)
    }

    func idle() async -> Set<String> {
        await steps(of: session.allTasks.filter { $0.countOfBytesSent == 0 && $0.countOfBytesReceived == 0 })
    }

    func cancel(_ steps: Set<String>) async {
        for task in await session.allTasks {
            guard let d = Self.parse(task.taskDescription), steps.contains(d.step) else { continue }
            lock.withLock { _ = takenBack.insert(task.taskIdentifier) }
            task.cancel()
        }
    }

    private func steps(of tasks: [URLSessionTask]) -> Set<String> {
        Set(tasks.compactMap { Self.parse($0.taskDescription)?.step })
    }

    // MARK: URLSession

    func urlSession(_ session: URLSession, task: URLSessionTask, didSendBodyData bytesSent: Int64,
                    totalBytesSent: Int64, totalBytesExpectedToSend: Int64) {
        guard let d = Self.parse(task.taskDescription) else { return }
        let pump = lock.withLock { self.pump }
        pump?.sent(step: d.step, bytes: totalBytesSent)
    }

    func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive data: Data) {
        lock.withLock { bodies[dataTask.taskIdentifier, default: Data()].append(data) }
    }

    func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didFinishDownloadingTo location: URL) {
        // The system removes `location` when this returns: moved now.
        guard let d = Self.parse(downloadTask.taskDescription) else { return }
        let status = (downloadTask.response as? HTTPURLResponse)?.statusCode ?? 0
        if (200..<300).contains(status), let saveTo = d.saveTo {
            try? FileManager.default.removeItem(at: saveTo)
            do {
                try FileManager.default.moveItem(at: location, to: saveTo)
            } catch {
                Self.log.error("download \(d.step, privacy: .public): \(error.localizedDescription, privacy: .public)")
            }
        } else {
            let body = (try? Data(contentsOf: location)) ?? Data()
            lock.withLock { refusals[downloadTask.taskIdentifier] = body }
        }
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        guard let d = Self.parse(task.taskDescription) else { return }
        let cancelled = lock.withLock { () -> Bool in
            guard takenBack.remove(task.taskIdentifier) != nil else { return false }
            bodies.removeValue(forKey: task.taskIdentifier)
            refusals.removeValue(forKey: task.taskIdentifier)
            return true
        }
        // Taken back: the core sends the step itself.
        if cancelled { return }
        let response = task.response as? HTTPURLResponse
        // No answer (the network): status 0, and the core waits and tries
        // again.
        let status = error == nil ? (response?.statusCode ?? 0) : 0
        let (body, pump) = lock.withLock {
            let b = bodies.removeValue(forKey: task.taskIdentifier) ?? refusals.removeValue(forKey: task.taskIdentifier) ?? Data()
            return (b, self.pump)
        }
        let headers = response?.allHeaderFields ?? [:]
        let sendable = headers.reduce(into: [String: String]()) { r, kv in
            if let k = kv.key as? String, let v = kv.value as? String { r[k] = v }
        }
        Task { await pump?.finished(step: d.step, status: status, headers: sendable, body: body, downloaded: nil, saveTo: nil) }
    }

    func urlSessionDidFinishEvents(forBackgroundURLSession session: URLSession) {
        let done = lock.withLock { () -> (() -> Void)? in
            defer { eventsDone = nil }
            return eventsDone
        }
        DispatchQueue.main.async { done?() }
    }

    // MARK: Descriptions

    static func describe(step: String, saveTo: URL?) -> String {
        saveTo.map { "\(step)\n\($0.path)" } ?? step
    }

    static func parse(_ description: String?) -> (step: String, saveTo: URL?)? {
        guard let description, !description.isEmpty else { return nil }
        let parts = description.split(separator: "\n", maxSplits: 1).map(String.init)
        return (parts[0], parts.count > 1 ? URL(fileURLWithPath: parts[1]) : nil)
    }
}
