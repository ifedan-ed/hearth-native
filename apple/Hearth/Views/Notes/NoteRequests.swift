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
    /// Counts the requests: what the shells watch to show Notes. They
    /// watched `pending`, which Notes' own place, once it existed, took
    /// (and set back to nil) in the same update, before the shell's
    /// watcher ran; that one then found nothing asked and stayed where it
    /// was, so New note made a note nobody was shown (Maintainer, 2026-12-10:
    /// "New note does nothing").
    private(set) var asked = 0
    /// The count when a shell last showed Notes for a request.
    @ObservationIgnored private var shown = 0

    func ask(_ r: NoteRequest) {
        pending = r
        asked += 1
    }

    /// Whether a request came since Notes was last shown for one (a shell
    /// made later, after sign-in again, is not sent to Notes by an old
    /// one); marks it shown.
    func takeShow() -> Bool {
        defer { shown = asked }
        return asked > shown
    }

    /// The request, taken by the place that opens it.
    func take() -> NoteRequest? {
        defer { pending = nil }
        return pending
    }
}
