// Notebooks and sections made, renamed, moved and deleted from the
// folders, as Hearth's web offers them in its Notes sidebar: what each
// folder allows, the change being asked about (FolderEdit, shown by the
// place's root view as an alert, a sheet or a confirmation), and the
// core's calls. The core makes each change on the device at once and
// sends it to Hearth (queued offline); its Notes events redraw the lists.

import Foundation
import HearthCore

/// A notebook or a section, as the folders' actions name it (Hearth's
/// ids are its files', never the same for a notebook and a section).
public struct NoteFolder: Hashable, Sendable, Identifiable {
    public let kind: NoteFolderKind
    public let id: Int64
    public let name: String

    public init(kind: NoteFolderKind, id: Int64, name: String) {
        self.kind = kind
        self.id = id
        self.name = name
    }
}

/// A folder change waiting for the person's answer.
public enum FolderEdit: Hashable, Sendable, Identifiable {
    /// A name for a new notebook.
    case newNotebook
    /// A name for a new section of a notebook.
    case newSection(book: Int64)
    /// A new name.
    case rename(NoteFolder)
    /// A new place among its siblings.
    case move(NoteFolder)
    /// Deleting (or leaving a shared notebook): confirmed first.
    case delete(NoteFolder, leave: Bool)
    /// A new name for a tag (NotesTags.swift).
    case renameTag(String)

    public var id: Self { self }

    /// The alert's or sheet's title.
    public var title: String {
        switch self {
        case .newNotebook: "New Notebook"
        case .newSection: "New Section"
        case .rename(let f): f.kind == .notebook ? "Rename Notebook" : "Rename Section"
        case .move(let f): "Move \(f.name)"
        case .delete(let f, let leave): leave ? "Leave \(f.name)" : "Delete \(f.name)"
        case .renameTag(let tag): "Rename #\(tag)"
        }
    }
}

/// What a folder allows (the web's menu: hidden where Hearth refuses).
public struct FolderActions: Equatable, Sendable {
    /// A section may be made in it (a notebook one may change).
    public var newSection = false
    public var rename = false
    /// It has siblings to move among.
    public var move = false
    public var delete = false
    /// Delete leaves it (a notebook shared with the person).
    public var leave = false

    /// Nothing allowed (a section of a notebook one may only read).
    public var isEmpty: Bool { !(newSection || rename || move || delete) }
}

/// One place a folder can be moved to: first, or after a sibling.
public struct FolderPlace: Identifiable, Equatable, Sendable {
    /// The sibling it goes after; 0 for first.
    public let after: Int64
    /// The sibling's name; empty for first.
    public let name: String
    /// It is there now.
    public let current: Bool
    public var id: Int64 { after }
}

extension NotesModel {
    /// A scope as it stands now: a placeholder Hearth has made since
    /// becomes Hearth's id, and a folder no longer here (deleted, on this
    /// device or elsewhere) becomes All Notes; a tag renamed here goes by
    /// its new name.
    public func current(_ scope: NotesScope) -> NotesScope {
        switch scope {
        case .all:
            return .all
        case .notebook(let id):
            let id = made[id] ?? id
            return books.contains { $0.id == id } ? .notebook(id) : .all
        case .section(let id):
            let id = made[id] ?? id
            return books.contains { $0.sections.contains { $0.id == id } } ? .section(id) : .all
        case .tag(let tag):
            return .tag(renamedTags[tag.lowercased()] ?? tag)
        }
    }

    /// What a notebook allows.
    public func actions(notebook id: Int64) -> FolderActions {
        guard let b = books.first(where: { $0.id == id }) else { return FolderActions() }
        if b.shared {
            return FolderActions(newSection: b.canEdit && !b.diary, delete: true, leave: true)
        }
        // A diary holds only its days, and leads the notebooks wherever
        // Hearth keeps it.
        if b.diary { return FolderActions(rename: b.canEdit, delete: b.canEdit) }
        let own = books.filter { !$0.shared && !$0.diary }
        // The Notes notebook holding the default folder stays, as it is.
        return FolderActions(newSection: b.canEdit, rename: b.canEdit && !b.fixed, move: b.canEdit && own.count > 1,
                             delete: b.canEdit && !b.fixed)
    }

    /// What a section allows: everything in a notebook one may change,
    /// but the default folder, Notes, is never renamed or deleted (as
    /// Apple Notes' Notes).
    public func actions(section id: Int64) -> FolderActions {
        guard let b = books.first(where: { $0.sections.contains { $0.id == id } }), b.canEdit,
              let s = b.sections.first(where: { $0.id == id }) else {
            return FolderActions()
        }
        return FolderActions(rename: !s.fixed, move: b.sections.count > 1, delete: !s.fixed)
    }

    /// Where a folder can go: first, then after each of its siblings (own
    /// notebooks, or the sections of its notebook), its own place marked.
    public func places(for folder: NoteFolder) -> [FolderPlace] {
        let siblings: [(Int64, String)]
        switch folder.kind {
        case .notebook:
            siblings = books.filter { !$0.shared && !$0.diary }.map { ($0.id, $0.name) }
        case .section:
            siblings = (books.first { $0.sections.contains { $0.id == folder.id } }?.sections ?? []).map { ($0.id, $0.name) }
        }
        guard let at = siblings.firstIndex(where: { $0.0 == folder.id }) else { return [] }
        let before = at == 0 ? Int64(0) : siblings[at - 1].0
        let others = siblings.filter { $0.0 != folder.id }
        return [FolderPlace(after: 0, name: "", current: before == 0)]
            + others.map { FolderPlace(after: $0.0, name: $0.1, current: $0.0 == before) }
    }

    /// The notebooks as the folders list them: one's own diary first.
    public var orderedBooks: [NoteBookInfo] {
        books.filter { $0.diary && !$0.shared } + books.filter { !$0.diary || $0.shared }
    }

    /// The diary a scope shows, or nil.
    public func diary(of scope: NotesScope) -> NoteBookInfo? {
        guard case .section(let id) = scope else { return nil }
        return books.first { $0.diary && $0.sections.contains { $0.id == id } }
    }

    /// Where a page is, for its line in a list: its section, or the diary,
    /// whose one section is all of it.
    public func place(of row: NoteRow) -> String {
        books.contains { $0.id == row.notebookId && $0.diary } ? row.notebook : row.section
    }

    /// The person has no diary of their own yet, so New Notebook offers
    /// one.
    public var canMakeDiary: Bool { !books.contains { $0.diary && !$0.shared } }

    /// Makes a notebook, or a diary, which is then shown (``toShow``);
    /// answers its scope to show, or nil (the notice says why).
    @discardableResult
    public func createNotebook(_ name: String, diary: Bool = false) async -> NotesScope? {
        let made = await folderChange { NotesScope.notebook(try await core.notesCreateNotebook(name: name, diary: diary)) }
        guard diary, case .notebook(let id)? = made, let days = books.first(where: { $0.id == id })?.sections.first else { return made }
        toShow = .section(days.id)
        return toShow
    }

    /// Makes a section at the end of a notebook; answers its scope.
    public func createSection(in book: Int64, _ name: String) async -> NotesScope? {
        await folderChange { NotesScope.section(try await core.notesCreateSection(notebook: book, name: name)) }
    }

    /// Renames a notebook or section.
    public func rename(_ folder: NoteFolder, to name: String) async {
        _ = await folderChange { try await core.notesRenameFolder(kind: folder.kind, id: folder.id, name: name) }
    }

    /// Moves a notebook or section just after `after` (0: first).
    public func move(_ folder: NoteFolder, after: Int64) async {
        _ = await folderChange { try await core.notesMoveFolder(kind: folder.kind, id: folder.id, after: after) }
    }

    /// Deletes a notebook or section with its notes (to Hearth's trash),
    /// or leaves a shared notebook.
    public func delete(_ folder: NoteFolder) async {
        _ = await folderChange { try await core.notesDeleteFolder(kind: folder.kind, id: folder.id) }
    }

    /// Runs a folder change: the folders and the list are read again
    /// whatever happened (a refusal puts Hearth's tree back), and a
    /// refusal is said once. The change's result crosses from the core's
    /// call back to the main actor, so it is Sendable (a scope, or none).
    private func folderChange<T: Sendable>(_ change: () async throws -> T) async -> T? {
        defer {
            reloadBooks()
            show(scope)
        }
        do {
            return try await change()
        } catch {
            failed(CoreErrors.message(error))
            return nil
        }
    }
}
