// The share sheet's two destinations (Maintainer, 2026-12-10): Files, where
// shared photos and files are uploaded into a folder picked, and Note,
// where words, links and pictures become a page in Quick Notes. What is
// decided here (which one a share starts on, the names the files keep,
// the folder offered, the uploads queued) is apart from the extension's
// views so the Linux tests reach it.

import Foundation
import HearthCore
import Observation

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

/// What one shared item is, as the share sheet reads its types.
public enum SharedKind: Sendable, Equatable {
    case picture, movie, file, link, text

    /// An item that is a file of its own (uploaded as it is).
    public var isFile: Bool { self == .picture || self == .movie || self == .file }
}

public enum ShareRouting {
    /// Files when anything shared is a file (a photo, a film, a
    /// document); Note for words and links alone.
    public static func destination(for kinds: [SharedKind]) -> ShareDestination {
        kinds.contains(where: \.isFile) ? .files : .note
    }
}

/// The names shared files keep in Hearth.
public enum ShareNames {
    /// The provider's own name with its type's extension (IMG_0412.HEIC:
    /// Photos' name, in the format the camera kept it), else the file's
    /// own name, else one made of the kind and the time ("Photo
    /// 2026-12-10 14.03.22.heic"), as an item with no name of its own has.
    /// A name the system made up (a temporary copy named by a UUID, as
    /// Photos may hand a video over with no name of its own:
    /// "91638622-C8C2-4FC5-9840-5D9F27CBA7CD.MOV", Maintainer's upload of
    /// 2026-12-11) is no name: the dated one is used, with the file's
    /// extension.
    public static func name(suggested: String?, extensions: [String], fileName: String?, kind: SharedKind,
                            at date: Date, timeZone: TimeZone = .current) -> String {
        if let named = PickedName.name(suggested: suggested, extensions: extensions), !madeUp(named) { return named }
        let file = fileName?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        if !file.isEmpty, !madeUp(file) {
            return file.replacingOccurrences(of: "/", with: "-")
        }
        let own = (file as NSString).pathExtension
        return dated(kind, ext: own.isEmpty ? extensions.first : own, at: date, timeZone: timeZone)
    }

    /// Whether a file's name was made up by the system: it starts with a
    /// UUID (a temporary copy's name, "<UUID>.MOV" or "<UUID>_L0_001.MOV").
    public static func madeUp(_ fileName: String) -> Bool {
        let stem = (fileName as NSString).deletingPathExtension
        return stem.count >= 36 && UUID(uuidString: String(stem.prefix(36))) != nil
    }

    /// "Photo 2026-12-10 14.03.22.heic": the kind and the local time, as
    /// scans and captures are named.
    public static func dated(_ kind: SharedKind, ext: String?, at date: Date, timeZone: TimeZone = .current) -> String {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = timeZone
        let c = calendar.dateComponents([.year, .month, .day, .hour, .minute, .second], from: date)
        let stamp = String(format: "%04d-%02d-%02d %02d.%02d.%02d", c.year ?? 0, c.month ?? 0, c.day ?? 0,
                           c.hour ?? 0, c.minute ?? 0, c.second ?? 0)
        let word = switch kind {
        case .picture: "Photo"
        case .movie: "Video"
        case .text, .link: "Text"
        case .file: "File"
        }
        guard let ext, !ext.isEmpty else { return "\(word) \(stamp)" }
        return "\(word) \(stamp).\(ext)"
    }

    /// The names of one share made distinct, in order: a name met again
    /// becomes "Name (2).ext", "Name (3).ext" (Hearth's own rule for a
    /// taken name), so two items of one share never ask for the same file
    /// (two edited photos both leave Photos as FullSizeRender.jpeg).
    public static func distinct(_ names: [String]) -> [String] {
        var taken = Set<String>()
        return names.map { name in
            var candidate = name
            var n = 2
            while taken.contains(candidate.lowercased()) {
                candidate = numbered(name, n)
                n += 1
            }
            taken.insert(candidate.lowercased())
            return candidate
        }
    }

    /// "Name (n).ext".
    static func numbered(_ name: String, _ n: Int) -> String {
        let ext = (name as NSString).pathExtension
        let stem = ext.isEmpty ? name : String(name.dropLast(ext.count + 1))
        return ext.isEmpty ? "\(stem) (\(n))" : "\(stem) (\(n)).\(ext)"
    }
}

/// A shared file staged for upload: in the core's staging folder (the
/// sheet's providers lend their files only while they are read), with
/// the name it takes in Hearth.
public struct StagedShare: Equatable, Sendable, Identifiable {
    public let file: URL
    public var name: String
    public let kind: SharedKind
    public var id: URL { file }

    public init(file: URL, name: String, kind: SharedKind) {
        self.file = file
        self.name = name
        self.kind = kind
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
