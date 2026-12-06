// Scan Document: Siri, Spotlight and the Shortcuts app open Hearth
// straight on the document camera (listed by HearthShortcuts); the scan
// is saved as New's Scan saves it. iPhone and iPad only: the Mac has no
// document camera.

#if os(iOS)
import AppIntents
import HearthKit

struct ScanDocumentIntent: AppIntent {
    static let title: LocalizedStringResource = "Scan Document"
    static let openAppWhenRun = true

    @MainActor
    func perform() async throws -> some IntentResult {
        SystemSearch.shared?.app.follow(.scan)
        return .result()
    }
}
#endif
