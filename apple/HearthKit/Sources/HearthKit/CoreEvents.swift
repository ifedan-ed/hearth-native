// The core's observer, as one stream the app model reads on the main actor.

import Foundation
import HearthCore

/// Something the core reported from one of its own threads.
public enum CoreEvent: Sendable, Equatable {
    /// A folder's cached rows changed: a shown folder reads them again.
    case folderChanged(path: String)
    /// Hearth ended the session (it answered 401 `unauthorized`).
    case signedOut
    /// Hearth wiped this device (401 `device_wiped`): the core deleted the
    /// account's data; the app deletes its own (AppModel.wipe).
    case wiped
    /// A transfer was added, finished, failed or met a conflict.
    case transfersChanged
    /// A transfer's bytes so far, and its speed (bytes a second).
    case transferProgress(id: Int64, done: Int64, size: Int64, perSecond: Int64)
}

/// The app's `CoreObserver`. The core calls it from any thread; it only
/// passes each call on, in order, to ``stream``, so nothing here touches
/// the UI's state off the main actor. `onFolderChanged` is also told at
/// once, on the core's thread: the File Provider's signal (the system's
/// Files app learns that a folder changed) needs no main actor. The
/// transfers' notices go only to `onNotice` (the app's diagnostics).
public final class CoreEvents: CoreObserver, @unchecked Sendable {
    /// The events, read once, by ``AppModel/run()``.
    public let stream: AsyncStream<CoreEvent>
    private let continuation: AsyncStream<CoreEvent>.Continuation
    private let onFolderChanged: @Sendable (String) -> Void
    private let onNotice: @Sendable (String) -> Void

    public init(
        onFolderChanged: @escaping @Sendable (String) -> Void = { _ in },
        onNotice: @escaping @Sendable (String) -> Void = { _ in }
    ) {
        let (stream, continuation) = AsyncStream.makeStream(of: CoreEvent.self)
        self.stream = stream
        self.continuation = continuation
        self.onFolderChanged = onFolderChanged
        self.onNotice = onNotice
    }

    public func folderChanged(path: String) {
        onFolderChanged(path)
        continuation.yield(.folderChanged(path: path))
    }

    public func signedOut() {
        continuation.yield(.signedOut)
    }

    public func wiped() {
        continuation.yield(.wiped)
    }

    public func transfersChanged() {
        continuation.yield(.transfersChanged)
    }

    public func transferProgress(id: Int64, done: Int64, size: Int64, perSecond: Int64) {
        continuation.yield(.transferProgress(id: id, done: done, size: size, perSecond: perSecond))
    }

    public func transferNotice(text: String) {
        onNotice(text)
    }
}
