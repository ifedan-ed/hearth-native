// Quick Note: Siri, Spotlight and the Shortcuts app open Hearth on a new
// note in Quick Notes (listed by HearthShortcuts).

import AppIntents

struct QuickNoteIntent: AppIntent {
    static let title: LocalizedStringResource = "Quick Note"
    static let openAppWhenRun = true

    @MainActor
    func perform() async throws -> some IntentResult {
        NoteRequests.shared.ask(.quick)
        return .result()
    }
}
