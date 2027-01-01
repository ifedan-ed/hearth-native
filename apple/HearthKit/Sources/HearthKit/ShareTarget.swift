// The share sheet's two destinations (Maintainer, 2026-12-10): Files, where
// shared photos and files are uploaded into a folder picked, and Note,
// where words, links and pictures become a page in Quick Notes. What is
// decided here (which one a share starts on, the folder offered, the
// uploads queued) is apart from the extension's views so the Linux tests
// reach it. The names the files keep are ShareKit's.

import Foundation
import HearthCore
import Observation
import ShareKit

/// Where Save sends what was shared.
public enum ShareDestination: String, CaseIterable, Sendable {
    case files, note

    /// The choice's label.
    public var label: String {
        switch self {
        case .files: "Files"
        case .note: "Note"
        }
    }
}

public enum ShareRouting {
    /// Files when anything shared is a file (a photo, a film, a
    /// document); Note for words and links alone.
    public static func destination(for kinds: [SharedKind]) -> ShareDestination {
        kinds.contains(where: \.isFile) ? .files : .note
    }
}

/// The share sheet's Files: the folder offered (the one the last share
/// went to, per account; else My files) and the uploads queued.
@MainActor
@Observable
public final class ShareToFiles {
    /// The start of this part's keys in the shared settings.
    public static let storePrefix = "share."

    public private(set) var items: [StagedShare]
    /// The staged files the core took: its uploads' now, never removed
    /// with the sheet's leftovers.
    public private(set) var queued: Set<URL> = []
    /// The folder the files go into.
    public var folder: String
    @ObservationIgnored private let core: any HearthProtocol
    @ObservationIgnored private let store: any SettingsStore
    @ObservationIgnored private let lastFolderKey: String

    public init(items: [StagedShare], core: any HearthProtocol, store: any SettingsStore, userId: Int64) {
        self.core = core
        self.store = store
        lastFolderKey = "\(Self.storePrefix)\(userId).lastFolder"
        folder = store.string(lastFolderKey) ?? "/"
        let names = ShareNames.distinct(items.map(\.name))
        self.items = zip(items, names).map { pair in StagedShare(file: pair.0.file, name: pair.1, kind: pair.0.kind) }
    }

    /// The folder as the person reads it: "My files", or every folder
    /// from the top ("Documents › Projects").
    public var folderShown: String {
        folder == "/" ? "My files" : folder.split(separator: "/").joined(separator: " › ")
    }

    /// Drops the items whose staged file is gone (taken out in Note).
    public func dropMissing() {
        items.removeAll { !FileManager.default.fileExists(atPath: $0.file.path) }
    }

    /// Queues every item as a new file in `folder` (the core owns the
    /// staged files from here and removes each once sent; a name Hearth
    /// already has there becomes "Name (2).ext": a share never replaces a
    /// file and never leaves a conflict to settle) and remembers the
    /// folder. Answers the transfers' ids; throws the first refusal, with
    /// the items before it queued and off the list, so a second Save sends
    /// only the rest. The core's work (each file taken into
    /// its store, a film of tens of megabytes) is done off the main
    /// thread, so the sheet keeps drawing its spinner meanwhile.
    @discardableResult
    public func queue() async throws -> [Int64] {
        let (core, folder, items) = (self.core, self.folder, self.items)
        let (ids, refusal) = await Task.detached { () -> ([Int64], (any Error)?) in
            var ids: [Int64] = []
            do {
                for i in items { ids.append(try core.uploadNew(local: i.file.path, owned: true, dir: folder, name: i.name)) }
            } catch {
                return (ids, error)
            }
            return (ids, nil)
        }.value
        queued.formUnion(items.prefix(ids.count).map(\.file))
        if let refusal {
            self.items.removeFirst(ids.count)
            throw refusal
        }
        store.set(folder, lastFolderKey)
        return ids
    }

    /// The folders in `dir` the device knows, read again from Hearth
    /// (offline: those known).
    public func subfolders(of dir: String) async -> [FileEntry] {
        _ = try? await core.refreshFolder(path: dir)
        let n = (try? core.folderCount(path: dir)) ?? 0
        let rows = (try? core.folderPage(path: dir, sort: .byName, offset: 0, limit: n)) ?? []
        return rows.filter(\.isDir)
    }
}
