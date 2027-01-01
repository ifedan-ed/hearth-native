// The system's search index (Spotlight on Apple): the person's recent and
// favourite files, so the device's own search finds them and a tap opens
// them in the app. Everything comes from the core's store on the device,
// never from Hearth. This file is the part without the system: which
// files are indexed, what changed since the last pass, and the passes
// themselves, off the main thread. The app gives it the system's index
// (SystemIndex over FilesDomainIndex; the Spotlight store in apple/Hearth/Platform/SystemSearch.swift).

import Foundation
import HearthCore

/// One file or folder as the system's search shows it.
public struct IndexedFile: Equatable, Sendable {
    /// Its identifier in the index: the app's own link to it
    /// (LinkRouter.link), which a tap on the result hands back to the
    /// app's link routing.
    public let identifier: String
    public let name: String
    public let isDir: Bool
    /// Hearth's type of it (the app turns it into the system's kind).
    public let mime: String
    /// The folder that holds it, as the result's second line names it.
    public let folder: String
    public let changed: Date
    /// A thumbnail already on the device (a file's path), when there is one.
    public let thumbnail: String?

    /// Everything a result shows, in one string: a file whose signature
    /// is the indexed one is not indexed again.
    var signature: String {
        [name, folder, mime, String(Int64(changed.timeIntervalSince1970 * 1000)), thumbnail ?? ""].joined(separator: "\u{1f}")
    }
}

/// Which files the index holds, and what a pass changes.
public enum SearchIndexPlan {
    /// The top folder's name in a result's second line (Files' own name
    /// for it).
    static let top = Place.myFiles.title

    /// The files to index, newest recent files first, then the
    /// favourites not among them, `limit` at most. Something shared with
    /// one that is not in one's files (no path) cannot be opened by path
    /// and is left out. `thumbnails`: the kept thumbnail of each path.
    public static func files(recent: [FileEntry], favourites: [FileEntry], thumbnails: [String: String],
                             limit: Int) -> [IndexedFile] {
        var seen = Set<String>()
        var out: [IndexedFile] = []
        for entry in recent + favourites where out.count < limit {
            guard !entry.path.isEmpty, seen.insert(entry.path).inserted,
                  let link = LinkRouter.link(to: entry.path, isDir: entry.isDir) else { continue }
            out.append(IndexedFile(
                identifier: link.absoluteString, name: entry.name, isDir: entry.isDir, mime: entry.mime,
                folder: folderName(entry.parent), changed: Date(timeIntervalSince1970: Double(entry.mtimeMs) / 1000),
                thumbnail: thumbnails[entry.path]))
        }
        return out
    }

    /// A folder's name from its path ("/" is the top).
    static func folderName(_ path: String) -> String {
        let name = (path as NSString).lastPathComponent
        return name.isEmpty || name == "/" ? top : name
    }

    /// What a pass does to an index that holds `indexed` (identifier to
    /// signature) so that it holds `files`: the new and changed ones are
    /// put, the ones no longer listed (deleted, moved, renamed, no longer
    /// recent or a favourite) removed.
    public static func changes(indexed: [String: String], files: [IndexedFile]) -> (put: [IndexedFile], remove: [String]) {
        let put = files.filter { indexed[$0.identifier] != $0.signature }
        let kept = Set(files.map(\.identifier))
        return (put, indexed.keys.filter { !kept.contains($0) }.sorted())
    }
}

/// The system's index, as the indexer needs it.
public protocol SystemIndex: Sendable {
    /// Adds the files, or replaces the ones already there.
    func put(_ files: [IndexedFile]) async throws
    func remove(_ identifiers: [String]) async throws
    /// Removes every file the indexer put (sign-out, wipe).
    func removeAll() async throws
}

/// The system's search store itself (CoreSpotlight on Apple): its three
/// calls, which ``FilesDomainIndex`` makes. A protocol so the choice of
/// what a clear removes is tested here, without the system.
public protocol SearchableStore: Sendable {
    /// Adds or replaces the files, as items of `domain`.
    func index(_ files: [IndexedFile], domain: String) async throws
    /// Removes items by identifier.
    func delete(identifiers: [String]) async throws
    /// Removes every item of these domains.
    func delete(domains: [String]) async throws
}

/// The files' part of the system's index: every file goes into a domain
/// of its own, and a clear removes that domain alone, so the other items
/// the app indexes (notes, NoteSpotlight) stay. (A clear of the whole
/// index at sign-out emptied Notes' entries too.)
public struct FilesDomainIndex: SystemIndex {
    /// The files' domain in the system's index.
    public static let domain = "com.danvics.hearth.files"
    private let store: any SearchableStore

    public init(store: any SearchableStore) {
        self.store = store
    }

    public func put(_ files: [IndexedFile]) async throws {
        try await store.index(files, domain: Self.domain)
    }

    public func remove(_ identifiers: [String]) async throws {
        try await store.delete(identifiers: identifiers)
    }

    public func removeAll() async throws {
        try await store.delete(domains: [Self.domain])
    }
}

/// What the indexer remembers between passes and starts: each indexed
/// file's signature by its identifier, and when everything was last put.
struct SearchIndexRecord: Codable, Equatable {
    var files: [String: String] = [:]
    /// Seconds since 1970.
    var putAt: Double = 0
}

/// Keeps the system's index like the device's lists. An actor, so every
/// pass runs off the main thread; it reads the core's store and the
/// record of what it indexed (a small file), and talks to the system.
/// A change starts a pass only after things have settled (`settle`), so a
/// burst of change reports is one pass, and the app's start is never one.
///
/// The system drops an indexed item after a month, and may lose its index
/// altogether: once the record is `renew` old, a pass puts everything
/// again, changed or not.
public actor SearchIndexer {
    /// How many files the index holds at most.
    public static let limit = 500
    /// How old the record gets before everything is put again.
    public static let renew: TimeInterval = 7 * 24 * 3600

    private let core: any HearthProtocol
    private let index: any SystemIndex
    /// The record's file (JSON).
    private let record: URL
    private let settle: Duration
    private let now: @Sendable () -> Date
    /// Told after a pass that changed the index.
    private let indexed: @Sendable () -> Void
    private var waiting: Task<Void, Never>?
    private var running = false
    private var again = false
    /// Counts clears: a pass that began before one writes nothing after it.
    private var generation = 0

    public init(core: any HearthProtocol, index: any SystemIndex, record: URL, settle: Duration = .seconds(2),
                now: @escaping @Sendable () -> Date = { Date() }, indexed: @escaping @Sendable () -> Void = {}) {
        self.core = core
        self.index = index
        self.record = record
        self.settle = settle
        self.now = now
        self.indexed = indexed
    }

    /// The device's lists may have changed: a pass follows once they have
    /// settled. From any thread; returns at once.
    public nonisolated func changed() {
        Task { await self.schedule() }
    }

    /// Signed out, or the device wiped: nothing of the account stays in
    /// the system's search.
    public func clear() async {
        waiting?.cancel()
        waiting = nil
        generation += 1
        forget()
        // A failure leaves the items to the next clear; the record is
        // gone either way, so nothing is taken for indexed.
        try? await index.removeAll()
    }

    /// One pass now (the tests' way in; the app goes through ``changed()``).
    public func run() async {
        if running {
            again = true
            return
        }
        running = true
        defer { running = false }
        repeat {
            again = false
            await pass()
        } while again
    }

    private func schedule() {
        waiting?.cancel()
        waiting = Task {
            try? await Task.sleep(for: settle)
            guard !Task.isCancelled else { return }
            await self.run()
        }
    }

    /// Reads the lists, and brings the index to them.
    private func pass() async {
        let began = generation
        // Signed out (or the store unreadable): nothing to index; what
        // was indexed went with the sign-out's clear.
        guard let files = try? listed() else { return }
        let before = read()
        let renewing = now().timeIntervalSince1970 - before.putAt >= Self.renew
        // Renewing: every file counts as changed; what left is still removed.
        let (changed, remove) = SearchIndexPlan.changes(indexed: before.files, files: files)
        let put = renewing ? files : changed
        guard !put.isEmpty || !remove.isEmpty else { return }
        var after = before
        // Each step is recorded only once the system took it: a failed
        // one is tried again by the next pass.
        if !remove.isEmpty, (try? await index.remove(remove)) != nil {
            for id in remove { after.files[id] = nil }
        }
        if !put.isEmpty, (try? await index.put(put)) != nil {
            for f in put { after.files[f.identifier] = f.signature }
            if renewing { after.putAt = now().timeIntervalSince1970 }
        }
        guard began == generation, after != before else { return }
        write(after)
        indexed()
    }

    /// The files to index, from the core's store alone.
    private func listed() throws -> [IndexedFile] {
        let limit = UInt64(Self.limit)
        let recent = try core.listPage(list: .recent, sort: nil, offset: 0, limit: limit).map(\.entry)
        let favourites = try core.listPage(list: .favourites, sort: nil, offset: 0, limit: limit).map(\.entry)
        let paths = (recent + favourites).filter { $0.hasPreview && !$0.path.isEmpty }.map(\.path)
        let kept = try core.thumbnailsKept(paths: paths)
        var thumbnails: [String: String] = [:]
        for (path, file) in zip(paths, kept) { thumbnails[path] = file }
        return SearchIndexPlan.files(recent: recent, favourites: favourites, thumbnails: thumbnails, limit: Self.limit)
    }

    /// The record; an empty one when there is none yet (or it cannot be
    /// read: everything is then put again, which replaces what is there).
    private func read() -> SearchIndexRecord {
        guard let data = try? Data(contentsOf: record) else { return SearchIndexRecord() }
        return (try? JSONDecoder().decode(SearchIndexRecord.self, from: data)) ?? SearchIndexRecord()
    }

    /// Keeps the record. One that cannot be written is removed, so the
    /// next pass starts from nothing rather than from an older record.
    private func write(_ kept: SearchIndexRecord) {
        do {
            try FileManager.default.createDirectory(at: record.deletingLastPathComponent(), withIntermediateDirectories: true)
            try JSONEncoder().encode(kept).write(to: record, options: .atomic)
        } catch {
            forget()
        }
    }

    private func forget() {
        try? FileManager.default.removeItem(at: record)
    }
}

/// The recent files Open Recent File offers, from the core's store.
public struct RecentFile: Equatable, Sendable {
    /// Its path in the person's tree.
    public let path: String
    public let name: String
    /// The folder that holds it, by name.
    public let folder: String
    /// Its type, as Hearth names it.
    public let mime: String

    /// The newest recent files on the device, `limit` at most; none while
    /// signed out.
    public static func newest(core: any HearthProtocol, limit: Int) -> [RecentFile] {
        let rows = (try? core.listPage(list: .recent, sort: nil, offset: 0, limit: UInt64(limit))) ?? []
        return rows.map(\.entry).filter { !$0.isDir && !$0.path.isEmpty }.map {
            RecentFile(path: $0.path, name: $0.name, folder: SearchIndexPlan.folderName($0.parent), mime: $0.mime)
        }
    }

    /// The files at `paths` that are still among the recent ones (the
    /// system asks for the ones it kept from an earlier choice).
    public static func among(core: any HearthProtocol, paths: [String], limit: Int) -> [RecentFile] {
        let wanted = Set(paths)
        return newest(core: core, limit: limit).filter { wanted.contains($0.path) }
    }
}
