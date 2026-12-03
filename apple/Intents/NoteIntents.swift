// New Note and Quick Note as App Intents: Siri, Spotlight and Shortcuts
// run them (the app's App Shortcuts), and so do the Control Center and
// Lock Screen controls (the widgets extension). Each opens the app, which
// opens the new note. Compiled into the app and the widgets extension:
// a control's intent runs in the app, but the extension names it.

import AppIntents
import Foundation
import Observation

/// A note asked for from outside the Notes place.
enum NoteRequest: Equatable, Sendable {
    /// A new note in the last section used.
    case new
    /// A Quick Note (into Quick Notes).
    case quick
    /// A note there is, by id.
    case open(String)
    /// Notes' list, nothing opened.
    case show
}

/// The note asked for, until the Notes place opens it (it may not exist
/// yet when the app was started for it).
@MainActor
@Observable
final class NoteRequests {
    static let shared = NoteRequests()
    private(set) var pending: NoteRequest?

    func ask(_ r: NoteRequest) {
        pending = r
    }

    /// The app's links for the shortcuts: hearth:///notes/new and
    /// hearth:///notes/quick (the Lock Screen widget opens these).
    /// Answers whether the link was one of them.
    func ask(_ url: URL) -> Bool {
        guard url.scheme == "hearth", url.host() == nil || url.host() == "" else { return false }
        switch url.path() {
        case "/notes/new": ask(.new)
        case "/notes/quick": ask(.quick)
        default: return false
        }
        return true
    }

    /// The request, taken by the place that opens it.
    func take() -> NoteRequest? {
        defer { pending = nil }
        return pending
    }
}

/// New Note: opens Hearth on a new note.
struct NewNoteIntent: AppIntent {
    static let title: LocalizedStringResource = "New Note"
    static let openAppWhenRun = true

    @MainActor
    func perform() async throws -> some IntentResult {
        NoteRequests.shared.ask(.new)
        return .result()
    }
}

/// Quick Note: opens Hearth on a new note in Quick Notes.
struct QuickNoteIntent: AppIntent {
    static let title: LocalizedStringResource = "Quick Note"
    static let openAppWhenRun = true

    @MainActor
    func perform() async throws -> some IntentResult {
        NoteRequests.shared.ask(.quick)
        return .result()
    }
}
