// What the person does to a file or folder: open, make, rename, move,
// delete, favourite, keep offline, save a copy, upload. Each goes through
// the core, which applies it to the cache at once and sends it to Hearth
// (queued while Hearth cannot be reached).

import Foundation
import HearthCore

/// How a file opens.
public enum Opening: Equatable, Sendable {
    /// The platform's viewer (Quick Look) on the file's bytes on the device.
    case preview(URL, stale: Bool)
    /// A screen of Hearth's, signed in, named `title` (office documents in
    /// Hearth Office, Typst documents in the Typst editor).
    case web(path: String, title: String)
    /// The PDF screen (PdfModel).
    case pdf(FileEntry)
    /// An EPUB book, in the app's own reader (ReaderModel).
    case book(fileId: Int64, title: String)
}

extension FileEntry {
    /// What typing immediately in Rename replaces. Only the final
    /// extension of an ordinary file stays outside the selection.
    public var renameSelection: Range<String.Index> {
        guard !isDir, !name.hasPrefix("."), let dot = name.lastIndex(of: "."),
              name.index(after: dot) != name.endIndex else { return name.startIndex..<name.endIndex }
        return name.startIndex..<dot
    }

    /// A book: EPUB, read in the app's own reader.
    public var isBook: Bool { mime == "application/epub+zip" || name.lowercased().hasSuffix(".epub") }

    /// Where Hearth's web opens the file, when it does: office documents in
    /// Hearth Office (to edit), Typst documents in the Typst editor. PDFs
    /// open on the PDF screen and books in the app's reader; anything
    /// else in the platform's viewer.
    public var webPath: String? {
        if isDir { return nil }
        let ext = (name as NSString).pathExtension.lowercased()
        if Self.office.contains(ext) { return "/office/\(id)" }
        if isTypst { return "/typst/\(id)" }
        return nil
    }

    /// A Typst document: opened in Hearth's Typst editor (preview, editing
    /// with others, export to PDF) at its own address, /typst/<id>, as an
    /// office file at /office/<id>.
    public var isTypst: Bool { !isDir && (name as NSString).pathExtension.lowercased() == "typ" }

    /// Where a document just made opens: webPath, and for a Typst one
    /// straight in its editor (?edit=1) rather than on its pages.
    public var madePath: String? {
        guard let path = webPath else { return nil }
        return isTypst ? path + "?edit=1" : path
    }
    /// A PDF (opened on the PDF screen).
    public var isPdf: Bool { !isDir && (mime == "application/pdf" || (name as NSString).pathExtension.lowercased() == "pdf") }

    /// An office document (opened in Hearth Office).
    public var isOffice: Bool { !isDir && Self.office.contains((name as NSString).pathExtension.lowercased()) }

    /// What Hearth Office edits: Word, Excel and PowerPoint and their
    /// OpenDocument kinds (the web's office.ts list, its common part).
    static let office: Set<String> = [
        "docx", "docm", "dotx", "doc", "odt", "ott", "rtf",
        "xlsx", "xlsm", "xltx", "xls", "ods", "ots", "csv",
        "pptx", "pptm", "potx", "ppsx", "ppt", "odp", "otp",
    ]

    /// Rights (FileItem.permissions).
    public var mayChange: Bool { perms & 2 != 0 }
    public var mayDelete: Bool { perms & 8 != 0 }
    public var mayShare: Bool { perms & 16 != 0 }
    /// A folder one may add to.
    public var mayCreate: Bool { isDir && perms & 4 != 0 }
}

extension FilesModel {
    /// Opens a file: PDFs on the PDF screen, books in the app's reader,
    /// office and Typst documents in Hearth's web (webPath), anything
    /// else in the platform's viewer from its bytes (fetched now unless a
    /// current copy is on the device; offline, an older copy is shown as
    /// it is).
    public func open(_ entry: FileEntry) async -> Opening? {
        if entry.isPdf { return .pdf(entry) }
        if !entry.isDir, entry.isBook { return .book(fileId: entry.id, title: entry.name) }
        if let path = entry.webPath { return .web(path: path, title: entry.name) }
        do {
            let o = try await core.openFile(path: entry.path)
            return .preview(URL(fileURLWithPath: o.local), stale: o.stale)
        } catch {
            tell(error)
            return nil
        }
    }

    /// The file at `path`, for opening it from outside its list (a result
    /// of the system's search, Open Recent File): its row on the device,
    /// read from Hearth with its folder first when the device never
    /// listed that folder. Nil, with a notice, when there is no such file.
    public func linkedFile(_ path: String) async -> FileEntry? {
        do {
            if let entry = try await row(at: path) { return entry }
            notice = "File not found"
        } catch {
            tell(error)
        }
        return nil
    }

    /// The file a link into Files names (`/files/all/<path>`), when it
    /// names a file: Hearth links a file it made or found there (a Copilot
    /// card's Open, a source), and its web opens such a link's file over
    /// its folder rather than listing it as a folder ("That is not a
    /// folder"). Nil for a folder, the top, or a path not found or not
    /// read: the folder's own screen then shows it, or why not.
    public func fileAtLink(_ path: String) async -> FileEntry? {
        guard path != "/", let found = try? await row(at: path), !found.isDir else { return nil }
        return found
    }

    /// The row at `path` on the device, read from Hearth with its folder
    /// first when the device never listed that folder; nil when there is
    /// none.
    private func row(at path: String) async throws -> FileEntry? {
        if let entry = try core.fileEntry(path: path) { return entry }
        _ = try await core.refreshFolder(path: (path as NSString).deletingLastPathComponent)
        return try core.fileEntry(path: path)
    }

    /// Makes a folder `name` in `dir`.
    public func makeFolder(in dir: String, name: String) async {
        await perform { _ = try await self.core.makeFolder(dir: dir, name: Self.cleaned(name)) }
    }

    public func rename(_ entry: FileEntry, to name: String) async {
        let name = Self.cleaned(name)
        guard !name.isEmpty, name != entry.name else { return }
        await perform { try await self.core.rename(path: entry.path, name: name) }
    }

    /// Moves into the folder `dir`, keeping the name.
    public func move(_ entry: FileEntry, into dir: String) async {
        guard dir != entry.parent, dir != entry.path, !dir.hasPrefix(entry.path + "/") else { return }
        await perform { try await self.core.moveInto(path: entry.path, dir: dir) }
    }

    /// Copies into the folder `dir` on Hearth, keeping the name (beside
    /// the original, Hearth's copy is "<name> copy"). A folder is not
    /// copied into itself.
    public func copy(_ entry: FileEntry, into dir: String) async {
        guard dir != entry.path, !dir.hasPrefix(entry.path + "/") else { return }
        await perform { _ = try await self.core.copyInto(path: entry.path, dir: dir) }
    }

    /// Deletes to Hearth's trash.
    public func delete(_ entry: FileEntry) async {
        await perform { try await self.core.delete(path: entry.path) }
    }

    /// Marks or unmarks a favourite. Favourites (the place, and Home's
    /// list) shows it at once: the device's list is read again (one
    /// unmarked is gone from it), then Hearth's (one marked is in it).
    /// Unmarked from within Favourites, the row used to stay there until
    /// the place was opened again.
    public func setFavourite(_ entry: FileEntry, _ on: Bool) async {
        await perform { try await self.core.setFavourite(path: entry.path, on: on) }
        await favouritesChanged()
    }

    /// Keeps a file or folder offline, or lets it go; fetching starts at
    /// once.
    public func keepOffline(_ entry: FileEntry, _ on: Bool) async {
        do {
            try core.keepOffline(path: entry.path, on: on)
        } catch {
            tell(error)
            return
        }
        if on { await perform { _ = try await self.core.catchUp(budgetMs: 0) } }
    }

    /// The bytes of a file on the device for a copy elsewhere (Save to
    /// Files, a share sheet): fetched as for opening.
    public func localCopy(_ entry: FileEntry) async -> URL? {
        do {
            return URL(fileURLWithPath: try await core.openFile(path: entry.path).local)
        } catch {
            tell(error)
            return nil
        }
    }

    /// Queues an upload of a file the app made in the staging folder
    /// (``stagingFile(named:)``): handed over, removed when done.
    public func upload(staged file: URL, into dir: String, name: String? = nil) {
        do {
            _ = try core.upload(local: file.path, owned: true, dir: dir, name: name ?? file.lastPathComponent, replace: false)
        } catch {
            tell(error)
        }
    }

    /// A new file's place in the core's staging folder (same volume as the
    /// core's files), under a folder of its own so the name stays.
    public func stagingFile(named name: String) throws -> URL {
        try stagingFolder().appendingPathComponent(Self.stagedName(name))
    }

    /// A new folder of its own in the core's staging folder, for a file
    /// whose name is known only later (a photo library item's, read with
    /// its bytes); the file's name there is ``stagedName(_:)``.
    public func stagingFolder() throws -> URL {
        let dir = URL(fileURLWithPath: try core.stagingDir()).appendingPathComponent(UUID().uuidString, isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }

    /// A name as a staged file has it (as Hearth takes it; "File" for none).
    public nonisolated static func stagedName(_ name: String) -> String {
        cleaned(name).isEmpty ? "File" : cleaned(name)
    }

    /// Copies a file the person picked into the staging folder and uploads
    /// it (the picked file stays where it was).
    public func upload(copyOf picked: URL, into dir: String) {
        do {
            let staged = try stagingFile(named: picked.lastPathComponent)
            try FileManager.default.copyItem(at: picked, to: staged)
            upload(staged: staged, into: dir)
        } catch {
            tell(error)
        }
    }

    /// A file to upload could not be read from the device: said.
    public func unread() { notice = FileWords.unread }

    /// Whether one may add to the folder at `path` (from its row in the
    /// folder above; the top is one's own).
    public func mayCreate(in path: String) -> Bool {
        guard path != "/" else { return true }
        return ((try? core.fileEntry(path: path)) ?? nil)?.mayCreate ?? true
    }

    /// A thumbnail of `entry` at `px` on the device, fetched once.
    public func thumbnail(_ entry: FileEntry, px: UInt32) async throws -> String? {
        try await core.thumbnail(path: entry.path, px: px)
    }

    /// A name as Hearth takes it: no slashes, no space at either end.
    nonisolated static func cleaned(_ name: String) -> String {
        name.replacingOccurrences(of: "/", with: "-").trimmingCharacters(in: .whitespacesAndNewlines)
    }

    /// Runs a change; a refusal is shown as a notice.
    func perform(_ work: @escaping @MainActor () async throws -> Void) async {
        do {
            try await work()
        } catch {
            tell(error)
        }
    }

    func tell(_ error: any Error) {
        if case CoreError.SignedOut = error { return }
        if case CoreError.Wiped = error { return }
        notice = CoreErrors.message(error)
    }
}

/// What is said of a file of the device that could not be read.
public enum FileWords {
    public static let unread = "This file could not be read"

    /// The same of several things shared or picked at once.
    public static func unread(_ count: Int) -> String {
        count == 1 ? "1 item could not be read" : "\(count) items could not be read"
    }
}
