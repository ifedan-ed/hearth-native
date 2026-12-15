// Search Hearth: Siri, Spotlight and the Shortcuts app open Hearth on
// Files' search with a phrase (listed by HearthShortcuts).

import AppIntents
import HearthKit

struct SearchHearthIntent: AppIntent {
    static let title: LocalizedStringResource = "Search Hearth"
    static let openAppWhenRun = true

    @Parameter(title: "Search")
    var phrase: String

    static var parameterSummary: some ParameterSummary {
        Summary("Search for \(\.$phrase)")
    }

    @MainActor
    func perform() async throws -> some IntentResult {
        SystemSearch.shared?.app.follow(.search(phrase))
        return .result()
    }
}
