// Open Recent File: Siri, Spotlight and the Shortcuts app open one of the
// recent files in Hearth (listed by HearthShortcuts). The files offered
// are the core's recent list on the device; Hearth is not asked.

import AppIntents
import HearthKit

struct OpenRecentFileIntent: AppIntent {
    static let title: LocalizedStringResource = "Open Recent File"
    static let openAppWhenRun = true

    @Parameter(title: "File")
    var file: RecentFileEntity

    static var parameterSummary: some ParameterSummary {
        Summary("Open \(\.$file)")
    }

    @MainActor
    func perform() async throws -> some IntentResult {
        SystemSearch.shared?.app.follow(.file(file.id))
        return .result()
    }
}

/// A recent file, as the system's pickers and Siri name it.
struct RecentFileEntity: AppEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "File"
    static let defaultQuery = RecentFileQuery()

    /// Its path in the person's tree.
    let id: String
    let name: String
    /// The folder that holds it, by name.
    let folder: String

    var displayRepresentation: DisplayRepresentation {
        DisplayRepresentation(title: "\(name)", subtitle: "\(folder)")
    }

    init(_ file: RecentFile) {
        id = file.path
        name = file.name
        folder = file.folder
    }
}

/// The recent files, read from the core's store on the device.
struct RecentFileQuery: EntityQuery {
    /// How many the pickers offer.
    private static let offered = 20

    /// The files chosen earlier (a saved shortcut, Siri's last answer)
    /// that are still among the recent ones the device holds.
    @MainActor
    func entities(for identifiers: [String]) async throws -> [RecentFileEntity] {
        guard let core = SystemSearch.shared?.app.core else { return [] }
        return RecentFile.among(core: core, paths: identifiers, limit: SearchIndexer.limit).map(RecentFileEntity.init)
    }

    @MainActor
    func suggestedEntities() async throws -> [RecentFileEntity] {
        guard let core = SystemSearch.shared?.app.core else { return [] }
        return RecentFile.newest(core: core, limit: Self.offered).map(RecentFileEntity.init)
    }
}
