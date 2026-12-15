// Office around its editor: New's document, spreadsheet and presentation
// (Hearth makes the file in the folder, blank in the admins' format or
// from a shared template, as the web's New does), and an office document
// another app hands over ("Open in Hearth" from Mail or Files) brought
// into a folder of Hearth's. Either way the app then opens the file in
// Office's editor (its /office/<id> page), which saves to that file.
//
// Where a handed-over document goes (Maintainer, 2026-12-04): the person
// picks the folder; the one offered is the folder the last document went
// to, else My files. Never over a file already there: a taken name
// becomes "Name (2).docx", as Hearth names new documents.

import Foundation
import HearthCore
import Observation

extension OfficeKind {
    /// New's choice for the kind (the web's New menu).
    public var title: String {
        switch self {
        case .document: "New document"
        case .spreadsheet: "New spreadsheet"
        case .presentation: "New presentation"
        }
    }

    /// The name a new one starts with (the web's).
    public var startName: String {
        switch self {
        case .document: "Document"
        case .spreadsheet: "Spreadsheet"
        case .presentation: "Presentation"
        }
    }

    /// The icon (design/icons.json) of the kind.
    public var icon: String {
        switch self {
        case .document: "ic_file_document"
        case .spreadsheet: "ic_file_sheet"
        case .presentation: "ic_file_slides"
        }
    }

    /// New's three, in the web's order.
    public static let all: [OfficeKind] = [.document, .spreadsheet, .presentation]
}

/// New's sheet for one document: its name, Blank or a shared template of
/// the kind, and Create.
@MainActor
@Observable
public final class NewDocumentModel: Identifiable {
    public let kind: OfficeKind
    /// The folder it is made in.
    public let dir: String
    public var name: String
    /// The shared templates of this kind (none until loaded, or none at all).
    public private(set) var templates: [OfficeTemplate] = []
    /// The template chosen; nil is Blank.
    public var template: Int64?
    public private(set) var busy = false
    public private(set) var error: String?
    @ObservationIgnored private let core: any HearthProtocol
    /// New documents' format (Account.office.format).
    @ObservationIgnored private let format: String

    public init(kind: OfficeKind, dir: String, format: String, core: any HearthProtocol) {
        self.kind = kind
        self.dir = dir
        self.format = format
        self.core = core
        name = kind.startName
    }

    /// The file's name as it will be made: the name typed and the
    /// extension of the template or the format.
    public var fileName: String {
        let ext = templates.first { $0.id == template }?.ext ?? officeExtension(kind: kind, format: format) ?? ""
        let base = trimmed.isEmpty ? kind.startName : trimmed
        return ext.isEmpty ? base : "\(base).\(ext)"
    }

    /// Create may be pressed.
    public var mayCreate: Bool { !trimmed.isEmpty && !busy }

    private var trimmed: String { name.trimmingCharacters(in: .whitespacesAndNewlines) }

    /// Reads the shared templates of the kind (none offline: Blank stays).
    public func loadTemplates() async {
        templates = ((try? await core.officeTemplates()) ?? []).filter { $0.kind == kind }
    }

    /// Makes the document; the file, to open in Office, or nil with
    /// `error` set (Hearth's words).
    public func create() async -> FileEntry? {
        guard mayCreate else { return nil }
        busy = true
        error = nil
        defer { busy = false }
        do {
            return try await core.officeNew(dir: dir, kind: kind, name: trimmed, template: template)
        } catch {
            self.error = CoreErrors.message(error)
            return nil
        }
    }
}

/// A document another app handed over, waiting for its folder; Open
/// brings it into Hearth (OfficeImport.bring).
@MainActor
@Observable
public final class OfficeImport: Identifiable {
    /// The start of this part's keys in the app's settings (a wiped
    /// device removes them with the rest of the account's).
    public static let storePrefix = "office."

    public nonisolated let id = UUID()
    /// The file as handed over, readable by the app (the app target
    /// copies one it may read only for a moment first: HandedOver).
    public let file: URL
    /// Its name in Hearth (before a taken name is made free).
    public let name: String
    /// The folder it goes into: the last one used, else My files.
    public var folder: String
    public private(set) var busy = false
    public private(set) var error: String?
    @ObservationIgnored private let core: any HearthProtocol
    @ObservationIgnored private let store: any SettingsStore
    /// The key of the account's folder last used.
    @ObservationIgnored private let lastFolderKey: String

    public init(file: URL, core: any HearthProtocol, store: any SettingsStore, userId: Int64) {
        self.file = file
        self.core = core
        self.store = store
        lastFolderKey = "\(Self.storePrefix)\(userId).lastFolder"
        name = file.lastPathComponent
        folder = store.string(lastFolderKey) ?? "/"
    }

    /// The folder as the person reads it: every folder from My files down
    /// ("/Documents/Projects" reads "Documents › Projects"), never only
    /// the last, so a deep one is told from another of the same name.
    public var folderShown: String {
        folder.split(separator: "/").joined(separator: " › ")
    }

    /// Whether `url` is a document Hearth takes from other apps: a file of
    /// a kind Office edits (the list the app registers for).
    public static func accepts(_ url: URL) -> Bool {
        url.isFileURL && FileEntry.office.contains(url.pathExtension.lowercased())
    }

    /// Copies the file into the core's staging folder and brings it into
    /// `folder` (sent now); the file in Hearth, to open in Office, or nil
    /// with `error` set. The folder is remembered for the next one. The
    /// system's copy (Hearth's Inbox) is removed once it is staged.
    public func bring() async -> FileEntry? {
        guard !busy else { return nil }
        busy = true
        error = nil
        defer { busy = false }
        do {
            let staged = URL(fileURLWithPath: try core.stagingDir())
                .appendingPathComponent(UUID().uuidString, isDirectory: true)
            try FileManager.default.createDirectory(at: staged, withIntermediateDirectories: true)
            let copy = staged.appendingPathComponent(name)
            try FileManager.default.copyItem(at: file, to: copy)
            if Self.isInbox(file) { try? FileManager.default.removeItem(at: file) }
            let entry = try await core.officeImport(local: copy.path, dir: folder, name: name)
            store.set(folder, lastFolderKey)
            return entry
        } catch {
            self.error = CoreErrors.message(error)
            return nil
        }
    }

    /// A copy made for the app (the system's Documents/Inbox, an "Open in"
    /// that does not open in place; or the app's own of a file it could
    /// read only while handed over, HandedOver.readable): the app's to
    /// remove.
    static func isInbox(_ url: URL) -> Bool {
        url.deletingLastPathComponent().lastPathComponent == "Inbox"
    }
}

extension FilesModel {
    /// New's sheet for a document of `kind` in `dir`, made in `format`.
    public func newDocument(_ kind: OfficeKind, in dir: String, format: String) -> NewDocumentModel {
        NewDocumentModel(kind: kind, dir: dir, format: format, core: core)
    }
}

extension TypstTemplate {
    /// The choice's label (the web's New Typst document).
    public var label: String {
        switch self {
        case .blank: "Blank"
        case .letter: "Letter"
        case .report: "Report"
        case .cv: "CV"
        }
    }

    /// The name a document from it starts with (the web's).
    public var startName: String {
        switch self {
        case .blank: "Document"
        case .letter: "Letter"
        case .report: "Report"
        case .cv: "CV"
        }
    }

    /// The four, in the web's order.
    public static let all: [TypstTemplate] = [.blank, .letter, .report, .cv]
}

/// New Typst document: where it starts from (Blank, a letter, a report, a
/// CV), its name (which follows the choice until the person types one of
/// their own, as on the web), Create; then it opens in the Typst editor.
@MainActor
@Observable
public final class NewTypstModel: Identifiable {
    /// The folder it is made in.
    public let dir: String
    public private(set) var template: TypstTemplate = .blank
    public var name = TypstTemplate.blank.startName
    public private(set) var busy = false
    public private(set) var error: String?
    @ObservationIgnored private let core: any HearthProtocol

    init(dir: String, core: any HearthProtocol) {
        self.dir = dir
        self.core = core
    }

    /// Picks where it starts; an untouched name follows the choice.
    public func choose(_ t: TypstTemplate) {
        if TypstTemplate.all.contains(where: { $0.startName == name }) { name = t.startName }
        template = t
    }

    private var trimmed: String { name.trimmingCharacters(in: .whitespacesAndNewlines) }

    /// The file's name as it will be made.
    public var fileName: String {
        let base = trimmed.isEmpty ? template.startName : trimmed
        return base.lowercased().hasSuffix(".typ") ? String(base.dropLast(4)) + ".typ" : base + ".typ"
    }

    public var mayCreate: Bool { !trimmed.isEmpty && !busy }

    /// Makes the document; the file, or nil with `error` set.
    public func create() async -> FileEntry? {
        guard mayCreate else { return nil }
        busy = true
        error = nil
        defer { busy = false }
        do {
            return try await core.typstNew(dir: dir, name: trimmed, template: template)
        } catch {
            self.error = CoreErrors.message(error)
            return nil
        }
    }
}

extension FilesModel {
    /// New Typst document's sheet for `dir`.
    public func newTypst(in dir: String) -> NewTypstModel {
        NewTypstModel(dir: dir, core: core)
    }
}
