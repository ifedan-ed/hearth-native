// The core's observer, as one stream the app model reads on the main actor.

import Foundation
import HearthCore

/// Something the core reported from one of its own threads.
public enum CoreEvent: Sendable, Equatable {
    /// A folder's cached rows changed: a shown folder reads them again.
    case folderChanged(path: String)
    /// Hearth ended the session (it answered 401 `unauthorized`).
    case signedOut
}

/// The app's `CoreObserver`. The core calls it from any thread; it only
/// passes each call on, in order, to ``stream``, so nothing here touches
/// the UI's state off the main actor.
public final class CoreEvents: CoreObserver {
    /// The events, read once, by ``AppModel/run()``.
    public let stream: AsyncStream<CoreEvent>
    private let continuation: AsyncStream<CoreEvent>.Continuation

    public init() {
        let (stream, continuation) = AsyncStream.makeStream(of: CoreEvent.self)
        self.stream = stream
        self.continuation = continuation
    }

    public func folderChanged(path: String) {
        continuation.yield(.folderChanged(path: path))
    }

    public func signedOut() {
        continuation.yield(.signedOut)
    }
}
