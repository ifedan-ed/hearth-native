// A note asked for from outside the Notes place: New note in the New
// menu, the New Note and Quick Note shortcuts (Siri, Spotlight,
// Shortcuts), a Spotlight result, the test builds' start. The shell shows
// Notes, which opens it.

import Foundation
import Observation

/// What is asked of Notes.
enum NoteRequest: Equatable, Sendable {
    /// A new note in the last section used.
    case new
    /// A Quick Note (into Quick Notes).
    case quick
    /// A note there is, by id.
    case open(String)
    /// Notes' list (iPhone: All Notes over the folders), nothing opened.
    case show
}

/// The request, until the Notes place takes it (it may not exist yet when
/// the app was started for it).
@MainActor
@Observable
final class NoteRequests {
    static let shared = NoteRequests()
    private(set) var pending: NoteRequest?

    func ask(_ r: NoteRequest) {
        pending = r
    }

    /// The request, taken by the place that opens it.
    func take() -> NoteRequest? {
        defer { pending = nil }
        return pending
    }
}
