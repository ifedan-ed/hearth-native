// Hearth in the system's Files app (iPhone and iPad): a replicated File
// Provider over the core's store in the App Group. Items are Hearth's
// ids; folders are read from the store and listed again from Hearth;
// changes since an anchor come from the store's change numbers. Contents
// are fetched by the core, and every change the Files app makes goes
// through the core as the app's own do (so an edit of a file that changed
// on Hearth meanwhile becomes the core's conflict, never an overwrite).

import FileProvider
import HearthCore
import HearthKit
import UniformTypeIdentifiers

final class FileProviderExtension: NSObject, NSFileProviderReplicatedExtension, @unchecked Sendable {
    let domain: NSFileProviderDomain
    /// Nil when the app has no session on this device (signed out).
    let core: Hearth?
    let catalog: ProviderCatalog?

    required init(domain: NSFileProviderDomain) {
        self.domain = domain
        // Its start and its end are kept too (with the memory used), so a
        // start the system cut short shows as a start with nothing after.
        Diagnostics.record("files", "start", detail: "began, \(Diagnostics.memoryLeft())", note: true)
        // Only the kept session: the extension never signs anyone in. Each
        // way this can fail is kept for Settings' Problems (Diagnostics).
        var made: Hearth?
        do {
            let core = try LaunchSettings.read().makeExtensionCore(observer: ExtensionObserver(domain: domain))
            do {
                if try core.restoreKept() != nil {
                    made = core
                } else {
                    Diagnostics.record("files", "start", detail: "no kept session (signed out)")
                }
            } catch {
                Diagnostics.record("files", "restore", error)
            }
        } catch {
            Diagnostics.record("files", "core", error)
        }
        core = made
        catalog = made.map { ProviderCatalog(core: $0) }
        super.init()
        if made != nil { Diagnostics.record("files", "start", detail: "ready, \(Diagnostics.memoryLeft())", note: true) }
    }

    func invalidate() {}

    // MARK: Reading

    func item(for identifier: NSFileProviderItemIdentifier, request: NSFileProviderRequest,
              completionHandler: @escaping (NSFileProviderItem?, Error?) -> Void) -> Progress {
        guard let catalog else {
            completionHandler(nil, Self.error(NSFileProviderError(.notAuthenticated), "item"))
            return Progress()
        }
        if identifier == .rootContainer {
            completionHandler(RootItem(), nil)
        } else if let e = catalog.item(identifier.rawValue) {
            completionHandler(Item(e, parent: catalog.parentIdentifier(e)), nil)
        } else {
            completionHandler(nil, NSFileProviderError(.noSuchItem))
        }
        return Progress()
    }

    func enumerator(for container: NSFileProviderItemIdentifier, request: NSFileProviderRequest) throws -> NSFileProviderEnumerator {
        guard let catalog else { throw Self.error(NSFileProviderError(.notAuthenticated), "enumerator") }
        if container == .trashContainer { throw NSFileProviderError(.noSuchItem) }
        let id = container == .rootContainer || container == .workingSet ? ProviderCatalog.root : container.rawValue
        return Enumerator(catalog: catalog, container: id, workingSet: container == .workingSet)
    }

    func fetchContents(for identifier: NSFileProviderItemIdentifier, version: NSFileProviderItemVersion?,
                       request: NSFileProviderRequest,
                       completionHandler: @escaping (URL?, NSFileProviderItem?, Error?) -> Void) -> Progress {
        let progress = Progress(totalUnitCount: 1)
        guard let core, let catalog, let e = catalog.item(identifier.rawValue) else {
            completionHandler(nil, nil, NSFileProviderError(.noSuchItem))
            return progress
        }
        // The system's handler, called once from the task below.
        nonisolated(unsafe) let completionHandler = completionHandler
        Task {
            do {
                // The core's own sender, in this process: the extension is
                // kept alive while the request is open.
                let opened = try await core.openFile(path: e.path)
                // The system takes the file it is handed: a copy, so the
                // core's copy stays.
                let tmp = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
                try FileManager.default.copyItem(at: URL(fileURLWithPath: opened.local), to: tmp)
                let now = catalog.item(identifier.rawValue) ?? e
                progress.completedUnitCount = 1
                completionHandler(tmp, Item(now, parent: catalog.parentIdentifier(now)), nil)
            } catch {
                completionHandler(nil, nil, Self.error(error, "fetch"))
            }
        }
        return progress
    }

    // MARK: Changes from the Files app

    func createItem(basedOn template: NSFileProviderItem, fields: NSFileProviderItemFields, contents url: URL?,
                    options: NSFileProviderCreateItemOptions = [], request: NSFileProviderRequest,
                    completionHandler: @escaping (NSFileProviderItem?, NSFileProviderItemFields, Bool, Error?) -> Void) -> Progress {
        guard let core, let catalog, let dir = catalog.path(of: Self.id(template.parentItemIdentifier)) else {
            completionHandler(nil, [], false, NSFileProviderError(.noSuchItem))
            return Progress()
        }
        let name = template.filename
        let isFolder = template.contentType == .folder || template.contentType?.conforms(to: .folder) == true
        nonisolated(unsafe) let completionHandler = completionHandler
        Task {
            do {
                if isFolder {
                    let e = try await core.makeFolder(dir: dir, name: name)
                    completionHandler(Item(e, parent: catalog.parentIdentifier(e)), [], false, nil)
                    return
                }
                guard let url else { throw NSFileProviderError(.noSuchItem) }
                let path = dir == "/" ? "/\(name)" : "\(dir)/\(name)"
                // The system asks again when it did not get an answer: the
                // upload queued the first time is gone on with, not doubled.
                if let waiting = ProviderRetry.waitingUpload(to: path, in: try core.transfers()) {
                    try await Self.send(waiting, core: core)
                } else {
                    let ids = try queueUploads(core: core, files: [Self.named(url, name)], into: dir)
                    for id in ids { try await Self.send(id, core: core) }
                }
                _ = try await core.refreshFolder(path: dir)
                guard let e = try core.fileEntry(path: path) else { throw NSFileProviderError(.serverUnreachable) }
                completionHandler(Item(e, parent: catalog.parentIdentifier(e)), [], false, nil)
            } catch {
                completionHandler(nil, [], false, Self.error(error, "create"))
            }
        }
        return Progress()
    }

    func modifyItem(_ item: NSFileProviderItem, baseVersion version: NSFileProviderItemVersion,
                    changedFields: NSFileProviderItemFields, contents newContents: URL?,
                    options: NSFileProviderModifyItemOptions = [], request: NSFileProviderRequest,
                    completionHandler: @escaping (NSFileProviderItem?, NSFileProviderItemFields, Bool, Error?) -> Void) -> Progress {
        guard let core, let catalog, let start = catalog.item(item.itemIdentifier.rawValue) else {
            completionHandler(nil, [], false, NSFileProviderError(.noSuchItem))
            return Progress()
        }
        let (id, filename, parent) = (item.itemIdentifier.rawValue, item.filename, Self.id(item.parentItemIdentifier))
        // A folder added to or taken from the Files app's Favorites: a rank
        // (any, Unranked too) is a favourite, none is not.
        let favourite = (item.favoriteRank ?? nil) != nil
        // The edit's base, read here: the version object is not Sendable,
        // its content version (Data) is.
        let baseContent = version.contentVersion
        nonisolated(unsafe) let completionHandler = completionHandler
        Task {
            var e = start
            do {
                if changedFields.contains(.parentItemIdentifier), let dir = catalog.path(of: parent), dir != e.parent {
                    try await core.moveInto(path: e.path, dir: dir)
                    e = catalog.item(id) ?? e
                }
                if changedFields.contains(.favoriteRank), favourite != e.favourite {
                    // Hearth's favourite, the web's and the app's star.
                    try await core.setFavourite(path: e.path, on: favourite)
                    e = catalog.item(id) ?? e
                }
                if changedFields.contains(.filename), filename != e.name {
                    try await core.rename(path: e.path, name: filename)
                    e = catalog.item(id) ?? e
                }
                if changedFields.contains(.contents), let newContents {
                    // Replaces only the version the edit started from: the
                    // one the Files app names (baseVersion). If this device
                    // has learnt of a newer one since, the edit must not go
                    // over it unseen: it waits as a conflict.
                    let current = Item(e, parent: catalog.parentIdentifier(e)).itemVersion.contentVersion
                    let transfer = baseContent == current
                        ? try core.saveEdit(path: e.path, local: newContents.path)
                        : try core.saveOlderEdit(path: e.path, local: newContents.path)
                    try await Self.send(transfer, core: core)
                    e = catalog.item(id) ?? e
                }
                completionHandler(Item(e, parent: catalog.parentIdentifier(e)), [], false, nil)
            } catch {
                completionHandler(nil, [], false, Self.error(error, "modify"))
            }
        }
        return Progress()
    }

    func deleteItem(identifier: NSFileProviderItemIdentifier, baseVersion version: NSFileProviderItemVersion,
                    options: NSFileProviderDeleteItemOptions = [], request: NSFileProviderRequest,
                    completionHandler: @escaping (Error?) -> Void) -> Progress {
        guard let core, let catalog, let e = catalog.item(identifier.rawValue) else {
            completionHandler(nil)
            return Progress()
        }
        nonisolated(unsafe) let completionHandler = completionHandler
        Task {
            do {
                try await core.delete(path: e.path)
                completionHandler(nil)
            } catch {
                completionHandler(Self.error(error, "delete"))
            }
        }
        return Progress()
    }

    // MARK: Helpers

    /// Sends one upload now and throws unless Hearth took it: the Files
    /// app is told an item is saved only when it is (ProviderFailure
    /// .afterUpload). The core keeps the bytes meanwhile (a conflict or a
    /// refusal is settled in the app; a waiting one is sent later).
    private static func send(_ transfer: Int64, core: Hearth) async throws {
        _ = try await core.runTransfers(budgetMs: 600_000, only: [transfer])
        let state = try core.transfers().first(where: { $0.id == transfer })?.state
        if let failure = ProviderFailure.afterUpload(state) { throw providerError(failure) }
    }

    /// The Files app's own error for a failure's case.
    static func providerError(_ failure: ProviderFailure) -> NSFileProviderError {
        let code: NSFileProviderError.Code = switch failure {
        case .serverUnreachable: .serverUnreachable
        case .notAuthenticated: .notAuthenticated
        case .noSuchItem: .noSuchItem
        case .filenameCollision: .filenameCollision
        case .insufficientQuota: .insufficientQuota
        case .cannotSynchronize: .cannotSynchronize
        }
        return NSFileProviderError(code)
    }

    static func id(_ identifier: NSFileProviderItemIdentifier) -> String {
        identifier == .rootContainer ? ProviderCatalog.root : identifier.rawValue
    }

    /// The new file under the name the Files app gave it.
    static func named(_ url: URL, _ name: String) -> URL {
        guard url.lastPathComponent != name else { return url }
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let to = dir.appendingPathComponent(name)
        try? FileManager.default.copyItem(at: url, to: to)
        return to
    }

    /// The Files app's own error for a failure (ProviderFailure: anything
    /// else shows there as "unknown error"), recorded for Problems first.
    static func error(_ e: Error, _ operation: String = "call") -> Error {
        Diagnostics.record("files", operation, e)
        if (e as NSError).domain == NSFileProviderErrorDomain { return e }
        return providerError(ProviderFailure.of(e))
    }
}

/// The core's observer in the extension: a folder that changed is told
/// to the Files app. The session's end, heard here first, is left as a
/// mark for the app (SessionEndMark): the extension's core has removed
/// the session and the store, and only the app can remove the rest (the
/// Files domain, Spotlight's entries, web data, a wipe's whole list).
/// The rest is the app's.
final class ExtensionObserver: CoreObserver, @unchecked Sendable {
    let domain: NSFileProviderDomain
    init(domain: NSFileProviderDomain) { self.domain = domain }
    func folderChanged(path: String) {
        NSFileProviderManager(for: domain)?.signalEnumerator(for: .workingSet) { _ in }
    }
    func signedOut() { SessionEndMark.leave(.signedOut) }
    func wiped() { SessionEndMark.leave(.wiped) }
    func transfersChanged() {}
    func transferProgress(id: Int64, done: Int64, size: Int64, perSecond: Int64) {}
    func transferNotice(text: String) {
        Diagnostics.record("files", "transfers", detail: text, note: true)
    }
}
