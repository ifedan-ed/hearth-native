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
    /// A plain text file the app's editor opens (.txt alone: other text
    /// kinds keep the system's viewer).
    public var isPlainText: Bool { !isDir && (name as NSString).pathExtension.lowercased() == "txt" }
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

    /// Reads the file's words (UTF-8; a file in another encoding is read
    /// as Latin-1 rather than refused).
    public func load() async {
        guard let local = await files.localCopy(entry) else {
            error = files.notice
            return
        }
        do {
            let data = try Data(contentsOf: local)
            text = String(data: data, encoding: .utf8) ?? String(decoding: data, as: UTF8.self)
            saved = text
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
