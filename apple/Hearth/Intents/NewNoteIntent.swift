// New Note: Siri, Spotlight and the Shortcuts app open Hearth on a new
// note (listed by HearthShortcuts).

import AppIntents

struct NewNoteIntent: AppIntent {
    static let title: LocalizedStringResource = "New Note"
    static let openAppWhenRun = true

    @MainActor
    func perform() async throws -> some IntentResult {
        NoteRequests.shared.ask(.new)
        return .result()
    }
}
