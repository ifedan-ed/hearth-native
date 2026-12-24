// Quick Note: Siri, Spotlight and the Shortcuts app open Hearth on a new
// note in Quick Notes (listed by HearthShortcuts). The widget's Quick note
// button is the same one, as Scan Document's is.

import AppIntents
#if !HEARTH_WIDGET
import HearthKit
#endif

struct QuickNoteIntent: AppIntent {
    static let title: LocalizedStringResource = "Quick Note"
    static let openAppWhenRun = true

    @MainActor
    func perform() async throws -> some IntentResult {
        #if !HEARTH_WIDGET
        SystemSearch.shared?.app.follow(.newNote(quick: true))
        #endif
        return .result()
    }
}
