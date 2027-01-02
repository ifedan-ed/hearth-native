// The shares waiting for a chat of Hearth Talk. Talk's share extension puts
// what another app shared here, in the App Group's container, and Talk
// takes it from here once the person chose its chat: an extension cannot
// open its app, and it has neither Talk's keys nor its chats.
//
// One folder a share: the files as they came, and share.json, written last.
// A folder without it is a share still being read, or one whose extension
// was ended while it read. The files are readable with the device unlocked
// alone, and are kept out of backups.

import Foundation

/// One share waiting for its chat: the words for the chat's field ("":
/// none) and the files to send.
public struct WaitingShare: Equatable, Sendable, Identifiable {
    public struct File: Equatable, Sendable {
        /// The copy in the box.
        public let url: URL
        /// The name it is sent under.
        public let name: String
    }

    public let id: String
    public let text: String
    public let files: [File]

    /// What it is in a word or two ("2 files", "Link", "Text"), for the
    /// notification: never the words themselves, which a locked screen
    /// would show.
    public var summary: String {
        switch files.count {
        case 0: Self.isLink(text) ? "Link" : "Text"
        case 1: "1 file"
        default: "\(files.count) files"
        }
    }

    /// The one question before files go to the chat `name`.
    public func question(_ name: String) -> String {
        files.count == 1 ? "Send to \(name)?" : "Send \(files.count) files to \(name)?"
    }

    private static func isLink(_ text: String) -> Bool {
        guard !text.contains(where: \.isWhitespace), let url = URL(string: text) else { return false }
        return url.scheme != nil
    }
}

/// The box itself: a folder of shares.
public struct ShareBox: Sendable {
    /// The Info.plist key naming Talk's App Group, in Talk and its extension.
    public static let groupKey = "TalkShareGroup"
    /// The thread of the notification that says a share waits.
    public static let thread = "share"
    /// A share without its share.json is left over once it is this old.
    static let abandonedAfter: TimeInterval = 60 * 60

    private let root: URL

    public init(root: URL) {
        self.root = root
    }

    #if canImport(Darwin)
    /// The box of this app or extension; nil when it names no App Group or
    /// has no right to it.
    public static var ofThisApp: ShareBox? {
        guard let group = Bundle.main.object(forInfoDictionaryKey: groupKey) as? String, !group.isEmpty,
              let container = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group) else { return nil }
        return ShareBox(root: container.appending(path: "Library/Application Support/Shares", directoryHint: .isDirectory))
    }
    #endif

    // MARK: The extension's side

    /// A new share's folder, for its files: its id.
    public func begin() throws -> String {
        let id = UUID().uuidString
        try FileManager.default.createDirectory(at: folder(id), withIntermediateDirectories: true)
        try Self.guarded(root)
        try Self.guarded(folder(id))
        return id
    }

    /// The folder of the share `id`.
    public func folder(_ id: String) -> URL {
        root.appendingPathComponent(id, isDirectory: true)
    }

    /// The share begun as `id` is whole: it waits for its chat from here.
    /// `files` lie in its folder, each in a folder of its own.
    public func keep(_ id: String, text: String, files: [StagedShare], at date: Date = Date()) throws -> WaitingShare {
        for f in files {
            try Self.guarded(f.file.deletingLastPathComponent())
            try Self.guarded(f.file)
        }
        let kept = Kept(at: date, text: text, files: files.map {
            Kept.File(path: "\($0.file.deletingLastPathComponent().lastPathComponent)/\($0.file.lastPathComponent)", name: $0.name)
        })
        #if os(iOS)
        let options: Data.WritingOptions = [.atomic, .completeFileProtection]
        #else
        let options: Data.WritingOptions = .atomic
        #endif
        try JSONEncoder().encode(kept).write(to: list(id), options: options)
        return WaitingShare(id: id, text: text, files: zip(files, kept.files).map { WaitingShare.File(url: $0.file, name: $1.name) })
    }

    /// The words for the chat's field: the texts and links shared, each
    /// once, a line each. `typed` is what the sharing app wrote beside
    /// them (a page's title): the words when there are no others.
    public static func words(typed: [String], shared: [String]) -> String {
        func lines(_ all: [String]) -> [String] {
            var seen = Set<String>()
            return all.map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }.filter { !$0.isEmpty && seen.insert($0).inserted }
        }
        let own = lines(shared)
        return (own.isEmpty ? lines(typed) : own).joined(separator: "\n")
    }

    // MARK: Talk's side

    /// The shares waiting, the oldest first, each with the files not sent
    /// yet. What was left over of a share never finished is removed.
    public func waiting(now: Date = Date()) -> [WaitingShare] {
        let fm = FileManager.default
        var found: [(at: Date, share: WaitingShare)] = []
        for id in (try? fm.contentsOfDirectory(atPath: root.path)) ?? [] {
            guard fm.fileExists(atPath: list(id).path) else {
                let begun = (try? fm.attributesOfItem(atPath: folder(id).path))?[.modificationDate] as? Date
                if let begun, now.timeIntervalSince(begun) > Self.abandonedAfter { remove(id) }
                continue
            }
            // Not readable: the device is locked, and the share stays.
            guard let data = try? Data(contentsOf: list(id)), let kept = try? JSONDecoder().decode(Kept.self, from: data) else { continue }
            let files = kept.files.map { WaitingShare.File(url: folder(id).appendingPathComponent($0.path), name: $0.name) }
                .filter { fm.fileExists(atPath: $0.url.path) }
            if files.isEmpty && kept.text.isEmpty {
                remove(id)
            } else {
                found.append((kept.at, WaitingShare(id: id, text: kept.text, files: files)))
            }
        }
        return found.sorted { ($0.at, $0.share.id) < ($1.at, $1.share.id) }.map(\.share)
    }

    /// A file of a share was sent, or refused: its copy goes.
    public func remove(_ file: WaitingShare.File) {
        try? FileManager.default.removeItem(at: file.url)
    }

    /// The share was sent or cancelled: nothing of it stays.
    public func remove(_ id: String) {
        try? FileManager.default.removeItem(at: folder(id))
    }

    /// Every share goes (a wiped device).
    public func removeAll() {
        try? FileManager.default.removeItem(at: root)
    }

    // MARK: Internals

    /// share.json.
    private struct Kept: Codable {
        struct File: Codable {
            /// Below the share's folder: the container itself may move.
            let path: String
            let name: String
        }

        let at: Date
        let text: String
        let files: [File]
    }

    private func list(_ id: String) -> URL {
        folder(id).appendingPathComponent("share.json")
    }

    /// Readable with the device unlocked alone, and never in a backup. A
    /// file moved here keeps the protection it had, so each is set.
    private static func guarded(_ url: URL) throws {
        #if os(iOS)
        // A Mac, where the package's tests run too, refuses this class.
        try FileManager.default.setAttributes([.protectionKey: FileProtectionType.complete], ofItemAtPath: url.path)
        #endif
        #if canImport(Darwin)
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        var url = url
        try url.setResourceValues(values)
        #endif
    }
}
