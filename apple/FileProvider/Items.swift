// The store's entries as the Files app's items, and the enumerators that
// page through a folder and through what changed.

import CryptoKit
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
    /// Each is a SHA-256 of its parts (32 bytes): the system takes versions
    /// of at most 128 bytes, and the metadata's parts hold the folder's
    /// path and the name, which together can be longer; an empty etag (a
    /// folder's) still gives a version.
    var itemVersion: NSFileProviderItemVersion {
        NSFileProviderItemVersion(contentVersion: Self.digest("\(entry.etag)|\(entry.size)"),
                                  metadataVersion: Self.digest("\(entry.name)|\(entry.parent)|\(entry.favourite)|\(entry.mtimeMs)"))
    }

    static func digest(_ text: String) -> Data { Data(SHA256.hash(data: Data(text.utf8))) }

    /// Hearth's favourites as the Files app's: a favourite folder shows
    /// under Favorites in its sidebar, and one added or removed there is
    /// sent back (modifyItem, .favoriteRank) as the app's star. Hearth keeps
    /// no order of favourites, so every one has the same rank.
    var favoriteRank: NSNumber? { entry.favourite ? NSNumber(value: 1) : nil }
    // No contentPolicy: on iOS the SDK offers only .inherited and
    // .downloadLazilyAndEvictOnRemoteUpdate (.downloadEagerlyAndKeepDownloaded
    // and requestDownloadForItem are macOS only, API_UNAVAILABLE(ios) in
    // NSFileProviderItem.h and NSFileProviderManager.h), and no item field
    // lets the Files app set one. Files kept offline in the app open in the
    // Files app without a network all the same: fetchContents hands over the
    // core's kept copy.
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
                // The first page of a listing, kept with its size: the
                // Files app's "Content Unavailable" with this line before
                // it was the system refusing what it was handed.
                if offset == 0 {
                    Diagnostics.record("files", "enumerate", detail: "\(container == ProviderCatalog.root ? "top" : "folder"): \(p.items.count) items, \(Diagnostics.memoryLeft())", note: true)
                }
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
        do {
            completionHandler(NSFileProviderSyncAnchor(ProviderCatalog.data(try catalog.anchor())))
        } catch {
            // No anchor: the system cannot ask for changes. Kept for Problems.
            Diagnostics.record("files", "anchor", error)
            completionHandler(nil)
        }
    }
}
