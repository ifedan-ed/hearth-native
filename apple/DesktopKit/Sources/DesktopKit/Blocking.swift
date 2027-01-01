// Every call into Hearth Desktop's shared code blocks (a status ask can
// wait for the sync service between two of the engine's steps; a sign-in
// waits for the person), so none runs on the main actor. They run on a
// queue of their own rather than on Swift's cooperative threads, which are
// few and must never wait long. The shared code's pure functions
// (qrCode, stopAction, folderChoice) do no I/O and are called where they are
// needed; conflictCopy only looks at one file's size and time.

import Dispatch

enum Blocking {
    /// Concurrent: a slow ask (a status behind a large chunk) never holds
    /// up Pause or a sign-in's next event.
    private static let queue = DispatchQueue(label: "com.danvics.hearth.desktop", qos: .userInitiated,
                                             attributes: .concurrent)

    /// Runs `work` off the main actor and hands back its result.
    static func run<T: Sendable>(_ work: @escaping @Sendable () throws -> T) async throws -> T {
        try await withCheckedThrowingContinuation { done in
            queue.async { done.resume(with: Result { try work() }) }
        }
    }

    /// The same for a call that cannot fail.
    static func run<T: Sendable>(_ work: @escaping @Sendable () -> T) async -> T {
        await withCheckedContinuation { done in
            queue.async { done.resume(returning: work()) }
        }
    }
}
