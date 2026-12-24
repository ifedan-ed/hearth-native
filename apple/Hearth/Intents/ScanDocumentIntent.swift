// Scan Document: Siri, Spotlight and the Shortcuts app open Hearth
// straight on the document camera (listed by HearthShortcuts); the scan
// is saved as New's Scan saves it. iPhone and iPad only: the Mac has no
// document camera. The widget's Scan button is the same one: compiled
// into the widget too, where it is only named, never run (the system runs
// it in the app, which it opens).

#if os(iOS)
import AppIntents
#if !HEARTH_WIDGET
import HearthKit
#endif

struct ScanDocumentIntent: AppIntent {
    static let title: LocalizedStringResource = "Scan Document"
    static let openAppWhenRun = true

    @MainActor
    func perform() async throws -> some IntentResult {
        #if !HEARTH_WIDGET
        SystemSearch.shared?.app.follow(.scan)
        #endif
        return .result()
    }
}
#endif
