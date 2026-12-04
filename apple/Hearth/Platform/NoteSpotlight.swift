// Notes in Spotlight: each note's title, first words and change date,
// from the device's store (HearthKit's NotesIndexSync decides what
// changed), in a domain of their own so sign-out and wipe remove them
// all at once. A tap on a result opens the note (RootView).

import CoreSpotlight
import HearthCore
import HearthKit
import UniformTypeIdentifiers

@MainActor
final class NoteSpotlight: NotesIndexer {
    /// The domain every note is indexed under.
    nonisolated static let domain = "com.danvics.hearth.notes"
    /// A note's id in the index (the domain's prefix keeps it apart from
    /// files the app may index).
    nonisolated static let prefix = "note:"
    private let index = CSSearchableIndex.default()

    func index(_ rows: [NoteRow]) {
        let items = rows.map { row -> CSSearchableItem in
            let a = CSSearchableItemAttributeSet(contentType: .text)
            a.title = row.title.isEmpty ? "New Note" : row.title
            a.contentDescription = row.snippet
            a.contentModificationDate = Date(timeIntervalSince1970: Double(row.updatedMs) / 1000)
            a.contentCreationDate = Date(timeIntervalSince1970: Double(row.createdMs) / 1000)
            return CSSearchableItem(uniqueIdentifier: Self.prefix + row.id, domainIdentifier: Self.domain, attributeSet: a)
        }
        index.indexSearchableItems(items) { _ in }
    }

    func remove(_ ids: [String]) {
        index.deleteSearchableItems(withIdentifiers: ids.map { Self.prefix + $0 }) { _ in }
    }

    func removeAll() {
        index.deleteSearchableItems(withDomainIdentifiers: [Self.domain]) { _ in }
    }

    /// The note a Spotlight result stands for, if it is one.
    nonisolated static func noteId(of activity: NSUserActivity) -> String? {
        guard let id = activity.userInfo?[CSSearchableItemActivityIdentifier] as? String, id.hasPrefix(prefix) else { return nil }
        return String(id.dropFirst(prefix.count))
    }
}
