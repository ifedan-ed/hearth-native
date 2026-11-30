// The store's entries as the Files app's items, and the enumerators that
// page through a folder and through what changed.

import FileProvider
import HearthCore
import HearthKit
import UniformTypeIdentifiers

/// One file or folder.
final class Item: NSObject, NSFileProviderItem {
    let entry: FileEntry
    let parent: String

    init(_ entry: FileEntry, parent: String) {
        self.entry = entry
        self.parent = parent
    }

    var itemIdentifier: NSFileProviderItemIdentifier { NSFileProviderItemIdentifier(ProviderCatalog.identifier(entry)) }
    var parentItemIdentifier: NSFileProviderItemIdentifier {
        parent == ProviderCatalog.root ? .rootContainer : NSFileProviderItemIdentifier(parent)
    }
    var filename: String { entry.name }
    var contentType: UTType {
        if entry.isDir { return .folder }
        return UTType(mimeType: entry.mime) ?? UTType(filenameExtension: (entry.name as NSString).pathExtension) ?? .data
    }
    var documentSize: NSNumber? { entry.isDir ? nil : NSNumber(value: entry.size) }
    var contentModificationDate: Date? { Date(timeIntervalSince1970: Double(entry.mtimeMs) / 1000) }
    var capabilities: NSFileProviderItemCapabilities {
        var c: NSFileProviderItemCapabilities = [.allowsReading]
        if entry.isDir { c.insert(.allowsContentEnumerating) }
        if entry.perms & 2 != 0 && !entry.isDir { c.insert(.allowsWriting) }
        if entry.perms & 4 != 0 && entry.isDir { c.insert(.allowsAddingSubItems) }
        if entry.perms & 8 != 0 { c.formUnion([.allowsRenaming, .allowsReparenting, .allowsDeleting]) }
        return c
    }
    /// The content's version is Hearth's etag; the metadata's changes with
    /// anything the Files app shows.
    var itemVersion: NSFileProviderItemVersion {
        NSFileProviderItemVersion(contentVersion: Data(entry.etag.utf8),
                                  metadataVersion: Data("\(entry.name)|\(entry.parent)|\(entry.favourite)|\(entry.mtimeMs)".utf8))
    }
    var favoriteRank: NSNumber? { entry.favourite ? NSNumber(value: 1) : nil }
}

/// The top of Hearth in the Files app.
final class RootItem: NSObject, NSFileProviderItem {
    var itemIdentifier: NSFileProviderItemIdentifier { .rootContainer }
    var parentItemIdentifier: NSFileProviderItemIdentifier { .rootContainer }
    var filename: String { "Hearth" }
    var contentType: UTType { .folder }
    var capabilities: NSFileProviderItemCapabilities { [.allowsReading, .allowsContentEnumerating, .allowsAddingSubItems] }
    /// A replicated provider's items all carry a version; the root's never
    /// changes (its contents are its children's).
    var itemVersion: NSFileProviderItemVersion {
        NSFileProviderItemVersion(contentVersion: Data("root".utf8), metadataVersion: Data("root".utf8))
    }
}

/// A folder's items in pages, from the store (listed again from Hearth
/// first, a 304 when unchanged); the working set's changes from the
/// store's change numbers.
final class Enumerator: NSObject, NSFileProviderEnumerator, @unchecked Sendable {
    let catalog: ProviderCatalog
    let container: String
    let workingSet: Bool

    init(catalog: ProviderCatalog, container: String, workingSet: Bool) {
        self.catalog = catalog
        self.container = container
        self.workingSet = workingSet
    }

    func invalidate() {}

    func enumerateItems(for observer: NSFileProviderEnumerationObserver, startingAt page: NSFileProviderPage) {
        // The working set's items come through its changes (the store as
        // a whole); its first enumeration is empty.
        if workingSet {
            observer.finishEnumerating(upTo: nil)
            return
        }
        let offset = page.rawValue.count == 8 ? UInt64(ProviderCatalog.anchor(page.rawValue) ?? 0) : 0
        // The system's observer, used once from the task below.
        nonisolated(unsafe) let observer = observer
        Task {
            if offset == 0 { try? await catalog.refresh(container) }
            do {
                let p = try catalog.page(container, from: offset)
                observer.didEnumerate(p.items.map { Item($0, parent: catalog.parentIdentifier($0)) })
                observer.finishEnumerating(upTo: p.next.map { NSFileProviderPage(ProviderCatalog.data(Int64($0))) })
            } catch {
                observer.finishEnumeratingWithError(FileProviderExtension.error(error, "enumerate"))
            }
        }
    }

    func enumerateChanges(for observer: NSFileProviderChangeObserver, from anchor: NSFileProviderSyncAnchor) {
        guard let from = ProviderCatalog.anchor(anchor.rawValue) else {
            observer.finishEnumeratingWithError(NSFileProviderError(.syncAnchorExpired))
            return
        }
        do {
            let c = try catalog.changes(since: from)
            observer.didUpdate(c.updated.map { Item($0, parent: catalog.parentIdentifier($0)) })
            observer.didDeleteItems(withIdentifiers: c.gone.map { NSFileProviderItemIdentifier($0) })
            observer.finishEnumeratingChanges(upTo: NSFileProviderSyncAnchor(ProviderCatalog.data(c.anchor)), moreComing: c.more)
        } catch {
            observer.finishEnumeratingWithError(FileProviderExtension.error(error, "changes"))
        }
    }

    func currentSyncAnchor(completionHandler: @escaping (NSFileProviderSyncAnchor?) -> Void) {
        completionHandler((try? catalog.anchor()).map { NSFileProviderSyncAnchor(ProviderCatalog.data($0)) })
    }
}
