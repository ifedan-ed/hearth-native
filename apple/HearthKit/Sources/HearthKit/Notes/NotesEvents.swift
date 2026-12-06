// The core's Notes observer, as one stream the Notes model reads on the
// main actor.

import Foundation
import HearthCore

/// Something the core reported about Notes from one of its own threads.
public enum NotesEvent: Sendable, Equatable {
    /// The lists changed: a shown list reads them again.
    case listChanged
    /// An open page changed from elsewhere: its editor takes the changes.
    case pageChanged(id: String)
    /// A page made on the device got Hearth's id.
    case renamed(from: String, to: String)
    /// A notebook or section made on the device got Hearth's id.
    case folderMade(from: Int64, to: Int64)
}

/// The app's `NotesObserver`. The core calls it from any thread; it only
/// passes each call on, in order, to ``stream``, so nothing here touches
/// the UI's state off the main actor (the same shape as ``CoreEvents``).
public final class NotesEvents: NotesObserver, @unchecked Sendable {
    /// The events, read once, by ``NotesModel``.
    public let stream: AsyncStream<NotesEvent>
    private let continuation: AsyncStream<NotesEvent>.Continuation

    public init() {
        let (stream, continuation) = AsyncStream.makeStream(of: NotesEvent.self)
        self.stream = stream
        self.continuation = continuation
    }

    public func notesChanged() {
        continuation.yield(.listChanged)
    }

    public func noteChanged(id: String) {
        continuation.yield(.pageChanged(id: id))
    }

    public func noteRenamed(from: String, to: String) {
        continuation.yield(.renamed(from: from, to: to))
    }

    public func noteFolderMade(from: Int64, to: Int64) {
        continuation.yield(.folderMade(from: from, to: to))
    }
}
