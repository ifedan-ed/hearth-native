// Files' New text file and the app's plain-text editor (Maintainer,
// 2026-12-10, in place of New note and Quick capture in Files' New menu).
// A new file is named as the web's New text file names one ("Text.txt";
// a taken name becomes "Text (2).txt", Hearth's rule for new documents),
// made in the folder at once, and opened in the editor; the editor keeps
// a text file's words and saves them back as an edit of that file.

import Foundation
import HearthCore
import Observation

extension FileEntry {
    /// A plain text file the app's editor opens (.txt, and Markdown below:
    /// other text kinds keep the system's viewer).
    public var isPlainText: Bool { !isDir && (name as NSString).pathExtension.lowercased() == "txt" }

    /// A Markdown file, by its name or its type: shown formatted, and its
    /// source edited in the same editor.
    public var isMarkdown: Bool {
        !isDir && (["md", "markdown"].contains((name as NSString).pathExtension.lowercased()) || mime == "text/markdown")
    }
}

extension FilesModel {
    /// The web's name for a new text file.
    public static let newTextName = "Text.txt"

    /// Makes an empty text file in `dir` under a free name, on Hearth now
    /// (the editor saves into it); nil, with a notice, when Hearth refuses
    /// or cannot be reached.
    public func newTextFile(in dir: String) async -> FileEntry? {
        do {
            let file = try stagingFile(named: Self.newTextName)
            try Data().write(to: file)
            return try await core.officeImport(local: file.path, dir: dir, name: Self.newTextName)
        } catch {
            tell(error)
            return nil
        }
    }
}

/// One text file in the editor: its words read from the device's copy
/// (fetched when there is none), and Save, which hands the words to the
/// core as an edit of the file (sent in the background, a conflict kept
/// as the person's copy, as every edit is).
@MainActor
@Observable
public final class TextFileModel: Identifiable {
    public nonisolated let id = UUID()
    public let entry: FileEntry
    public var text = ""
    public private(set) var loaded = false
    public private(set) var error: String?
    /// The words are being edited; otherwise they are shown (Markdown
    /// formatted).
    public private(set) var editing = false
    /// The words may be edited: the person may change the file, and it was
    /// read as it is (saving text of another encoding would change it).
    public private(set) var mayEdit = false
    /// The device's copy, to pass on.
    public private(set) var local: URL?
    @ObservationIgnored private var saved = ""
    @ObservationIgnored private let files: FilesModel

    public init(entry: FileEntry, files: FilesModel) {
        self.entry = entry
        self.files = files
    }

    /// The save's error read: the words stay to be saved again.
    public func clearError() { error = nil }

    /// Whether the words differ from those last read or saved.
    public var changed: Bool { loaded && text != saved }

    /// Edit: from the formatted text to its source.
    public func edit() { if mayEdit { editing = true } }

    /// Done while editing: saves. True when the file is to be closed, false
    /// when it stays open (a refusal, or Markdown shown formatted again).
    public func finish() async -> Bool {
        guard editing else { return true }
        guard save() else { return false }
        guard entry.isMarkdown else { return true }
        editing = false
        if let now = await files.localCopy(entry) { local = now }
        return false
    }

    /// Reads the file's words (UTF-8; a file in another encoding is shown
    /// as Latin-1 rather than refused, and not edited). A .txt opens in
    /// the editor at once, Markdown formatted.
    public func load() async {
        guard let local = await files.localCopy(entry) else {
            error = files.notice
            return
        }
        do {
            let data = try Data(contentsOf: local)
            let words = String(data: data, encoding: .utf8)
            text = words ?? String(data: data, encoding: .isoLatin1) ?? ""
            saved = text
            self.local = local
            mayEdit = words != nil && entry.mayChange
            editing = mayEdit && !entry.isMarkdown
            loaded = true
        } catch {
            self.error = error.localizedDescription
        }
    }

    /// Hands the words to the core as an edit of the file; true when it
    /// took them (or there was nothing to save).
    public func save() -> Bool {
        guard changed else { return true }
        do {
            let draft = try files.stagingFile(named: entry.name)
            try Data(text.utf8).write(to: draft)
            // The core keeps the bytes in a file of its own: the draft goes.
            defer { try? FileManager.default.removeItem(at: draft.deletingLastPathComponent()) }
            _ = try files.core.saveEdit(path: entry.path, local: draft.path)
            saved = text
            return true
        } catch {
            self.error = CoreErrors.message(error)
            return false
        }
    }
}
