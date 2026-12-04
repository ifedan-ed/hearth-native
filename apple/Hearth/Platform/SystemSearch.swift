// The app's part in the system's search and quick actions: Spotlight's
// index of the recent and favourite files (notes are NoteSpotlight's) (CoreSpotlight under
// HearthKit's SearchIndexer, which decides what is indexed and when), a
// tap on a result handed to the app's link routing, and the app model
// the App Intents (Intents/) reach when Siri, Spotlight or the Shortcuts
// app run them.

import CoreSpotlight
import HearthCore
import HearthKit
import SwiftUI
import UniformTypeIdentifiers

/// One per start of the app (Startup makes it with the app model).
@MainActor
final class SystemSearch {
    /// The running app's; nil until a server is kept (the Server screen).
    static var shared: SystemSearch?

    /// Where the intents send what they open.
    let app: AppModel
    private let indexer: SearchIndexer

    init(app: AppModel, core: any HearthProtocol) {
        self.app = app
        // In the caches: a restored backup brings no index, so it must
        // bring no record of one either; a wipe deletes it with the rest.
        let record = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("search-index", isDirectory: true).appendingPathComponent("record.json")
        // The recent files changed: Open Recent File's phrases follow.
        indexer = SearchIndexer(core: core, index: SpotlightIndex(), record: record,
                                indexed: { HearthShortcuts.updateAppShortcutParameters() })
    }

    /// The device's lists may have changed: the index follows, off the
    /// main thread, once they have settled.
    func filesChanged() {
        indexer.changed()
    }

    /// Signed out or wiped: nothing of the account stays in Spotlight.
    func clear() {
        let indexer = indexer
        Task { await indexer.clear() }
    }
}

/// Spotlight's index, for the indexer: each file with its name, kind,
/// folder, change date and the thumbnail the device already has.
struct SpotlightIndex: SystemIndex {
    /// The items' group in the index: the files' own, so clearing them
    /// leaves Notes' (NoteSpotlight) alone.
    private static let domain = "com.danvics.hearth.files"

    func put(_ files: [IndexedFile]) async throws {
        let items = files.map { file in
            CSSearchableItem(uniqueIdentifier: file.identifier, domainIdentifier: Self.domain, attributeSet: Self.attributes(file))
        }
        try await done { CSSearchableIndex.default().indexSearchableItems(items, completionHandler: $0) }
    }

    func remove(_ identifiers: [String]) async throws {
        try await done { CSSearchableIndex.default().deleteSearchableItems(withIdentifiers: identifiers, completionHandler: $0) }
    }

    func removeAll() async throws {
        try await done { CSSearchableIndex.default().deleteSearchableItems(withDomainIdentifiers: [Self.domain], completionHandler: $0) }
    }

    /// What a result shows.
    private static func attributes(_ file: IndexedFile) -> CSSearchableItemAttributeSet {
        let type = kind(file)
        let set = CSSearchableItemAttributeSet(contentType: type)
        set.title = file.name
        set.displayName = file.name
        set.kind = type.localizedDescription
        set.containerDisplayName = file.folder
        set.contentModificationDate = file.changed
        // The picture's bytes, not its place: the core's thumbnails are
        // in the App Group's folder, which Spotlight does not read.
        if let thumbnail = file.thumbnail {
            set.thumbnailData = try? Data(contentsOf: URL(fileURLWithPath: thumbnail))
        }
        return set
    }

    /// The system's kind of a file: by its name's extension (Hearth's own
    /// type of it is often the general one), else by Hearth's type.
    private static func kind(_ file: IndexedFile) -> UTType {
        if file.isDir { return .folder }
        return UTType(filenameExtension: (file.name as NSString).pathExtension) ?? UTType(mimeType: file.mime) ?? .data
    }

    /// Runs one of the index's calls and waits for its answer.
    private func done(_ call: (@escaping @Sendable ((any Error)?) -> Void) -> Void) async throws {
        try await withCheckedThrowingContinuation { (waiting: CheckedContinuation<Void, any Error>) in
            call { error in
                if let error { waiting.resume(throwing: error) } else { waiting.resume() }
            }
        }
    }
}

/// A tap on one of Hearth's results in the system's search, the one
/// handler for every kind: a note opens in Notes (NoteSpotlight's
/// identifiers); a file's or folder's identifier is the app's own link to
/// it (LinkRouter.link), so it goes where every link goes.
struct SystemSearchResults: ViewModifier {
    @Environment(AppModel.self) private var app

    func body(content: Content) -> some View {
        content.onContinueUserActivity(CSSearchableItemActionType) { activity in
            if let note = NoteSpotlight.noteId(of: activity) {
                NoteRequests.shared.ask(.open(note))
                return
            }
            guard let identifier = activity.userInfo?[CSSearchableItemActivityIdentifier] as? String,
                  let link = URL(string: identifier) else { return }
            app.open(link)
        }
    }
}
