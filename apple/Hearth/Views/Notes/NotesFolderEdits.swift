// Notebooks and sections made, renamed, moved and deleted: the folders'
// menu (context menus on the folders and the sidebar), their swipes, and
// the questions each change asks (a name in an alert, a place in a sheet,
// a confirmation before deleting), shown once per place from the model's
// `editing` (NotesPhone on iPhone; the shell's split view on iPad and the
// Mac). The model (HearthKit's NotesFolders) says what each folder allows.

import HearthCore
import HearthKit
import SwiftUI

/// A folder's actions as menu items (a context menu's content).
struct FolderMenu: View {
    let notes: NotesModel
    let folder: NoteFolder

    var body: some View {
        let can = allowed
        if can.newSection {
            Button { notes.editing = .newSection(book: folder.id) } label: {
                Label { Text("New Section") } icon: { Image("ic_add") }
            }
        }
        if can.rename {
            Button { notes.editing = .rename(folder) } label: {
                Label { Text("Rename") } icon: { Image("ic_edit") }
            }
            .accessibilityIdentifier("folder.rename")
        }
        if can.move {
            Button { notes.editing = .move(folder) } label: {
                Label { Text("Move") } icon: { Image("ic_folder_move") }
            }
            .accessibilityIdentifier("folder.move")
        }
        if can.delete {
            Divider()
            Button(role: .destructive) { notes.editing = .delete(folder, leave: can.leave) } label: {
                Label { Text(can.leave ? "Leave" : "Delete") } icon: { Image("ic_delete") }
            }
            .accessibilityIdentifier("folder.delete")
        }
    }

    private var allowed: FolderActions {
        folder.kind == .notebook ? notes.actions(notebook: folder.id) : notes.actions(section: folder.id)
    }
}

extension View {
    /// A folder row's context menu and swipes (delete and move at the
    /// trailing edge, as Apple Notes' folders swipe; rename at the
    /// leading).
    func folderActions(_ notes: NotesModel, _ folder: NoteFolder) -> some View {
        let can = folder.kind == .notebook ? notes.actions(notebook: folder.id) : notes.actions(section: folder.id)
        return contextMenu { FolderMenu(notes: notes, folder: folder) }
            .swipeActions(edge: .trailing) {
                if can.delete {
                    Swipe.delete(can.leave ? "Leave" : "Delete") { notes.editing = .delete(folder, leave: can.leave) }
                }
                if can.move {
                    Button { notes.editing = .move(folder) } label: {
                        Label { Text("Move") } icon: { Image("ic_folder_move") }
                    }
                    .accessibilityIdentifier("folder.swipe.move")
                }
            }
            .swipeActions(edge: .leading) {
                if can.rename {
                    Button { notes.editing = .rename(folder) } label: {
                        Label { Text("Rename") } icon: { Image("ic_edit") }
                    }
                }
            }
    }
}

/// The questions of the folder change being asked (the model's
/// `editing`), on the view it is attached to.
struct FolderDialogs: ViewModifier {
    let notes: NotesModel
    @State private var name = ""
    @Environment(\.colours) private var colours

    func body(content: Content) -> some View {
        let editing = notes.editing
        content
            .alert(editing?.title ?? "", isPresented: naming) {
                TextField("Name", text: $name)
                    .accessibilityIdentifier("folder.name")
                Button("Cancel", role: .cancel) {}
                Button(isSection ? "Create" : "Save") { submit(editing) }
                    .disabled(name.trimmingCharacters(in: .whitespaces).isEmpty)
                    .accessibilityIdentifier("folder.name.save")
            }
            .confirmationDialog(editing?.title ?? "", isPresented: deleting, titleVisibility: .visible) {
                if case .delete(let folder, let leave) = editing {
                    Button(leave ? "Leave" : "Delete", role: .destructive) { Task { await notes.delete(folder) } }
                        .accessibilityIdentifier("folder.delete.confirm")
                }
            }
            .sheet(isPresented: newNotebook) {
                NewNotebookSheet(notes: notes)
                    .environment(\.colours, colours)
            }
            .sheet(item: renamingTag) { tag in
                RenameTagSheet(notes: notes, tag: tag.src)
                    .environment(\.colours, colours)
            }
            .sheet(item: moving) { folder in
                MoveFolderSheet(notes: notes, folder: folder)
                    .environment(\.colours, colours)
            }
            .onChange(of: editing) {
                if case .rename(let f) = editing { name = f.name } else { name = "" }
            }
    }

    private var isSection: Bool {
        if case .newSection = notes.editing { true } else { false }
    }

    /// Makes or renames with the name typed.
    private func submit(_ edit: FolderEdit?) {
        let typed = name
        Task {
            switch edit {
            case .newSection(let book):
                _ = await notes.createSection(in: book, typed)
            case .rename(let folder):
                await notes.rename(folder, to: typed)
            default:
                break
            }
        }
    }

    private var naming: Binding<Bool> {
        Binding(get: {
            switch notes.editing {
            case .newSection, .rename: true
            default: false
            }
        }, set: { if !$0 { notes.editing = nil } })
    }

    private var newNotebook: Binding<Bool> {
        Binding(get: { notes.editing == .newNotebook }, set: { if !$0 { notes.editing = nil } })
    }

    private var deleting: Binding<Bool> {
        Binding(get: { if case .delete = notes.editing { true } else { false } },
                set: { if !$0 { notes.editing = nil } })
    }

    private var renamingTag: Binding<DrawingItem?> {
        Binding(get: { if case .renameTag(let t) = notes.editing { DrawingItem(src: t) } else { nil } },
                set: { if $0 == nil { notes.editing = nil } })
    }

    private var moving: Binding<NoteFolder?> {
        Binding(get: { if case .move(let f) = notes.editing { f } else { nil } },
                set: { if $0 == nil { notes.editing = nil } })
    }
}

/// The folder questions where Notes may be absent (the iPad and Mac
/// shell, whose sidebar holds the folders).
struct OptionalFolderDialogs: ViewModifier {
    let notes: NotesModel?

    func body(content: Content) -> some View {
        if let notes {
            content.modifier(FolderDialogs(notes: notes))
        } else {
            content
        }
    }
}

/// A new notebook: its name, and Notebook or Diary while the person has no
/// diary of their own (an alert holds no such choice).
struct NewNotebookSheet: View {
    let notes: NotesModel
    @State private var name = ""
    @State private var diary = false
    @FocusState private var typing: Bool
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            Form {
                if notes.canMakeDiary {
                    Picker("Kind", selection: $diary) {
                        Text("Notebook").tag(false)
                        Text("Diary").tag(true)
                    }
                    .pickerStyle(.segmented)
                    .labelsHidden()
                    .accessibilityIdentifier("folder.kind")
                }
                TextField("Name", text: $name)
                    .focused($typing)
                    .onSubmit(create)
                    .accessibilityIdentifier("folder.name")
            }
            .navigationTitle(FolderEdit.newNotebook.title)
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #else
            .frame(minWidth: 360, minHeight: 160)
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(role: .cancel) { dismiss() } label: { Text("Cancel") }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Create", action: create)
                        .disabled(blank)
                        .accessibilityIdentifier("folder.name.save")
                }
            }
            .onAppear { typing = true }
        }
        .presentationDetents([.medium, .large])
    }

    private var blank: Bool { name.trimmingCharacters(in: .whitespaces).isEmpty }

    private func create() {
        guard !blank else { return }
        let (typed, kind) = (name, diary)
        Task { await notes.createNotebook(typed, diary: kind) }
        dismiss()
    }
}

/// Where a notebook or section goes: first, or after one of its
/// siblings; its own place checked.
struct MoveFolderSheet: View {
    let notes: NotesModel
    let folder: NoteFolder
    @Environment(\.dismiss) private var dismiss
    @Environment(\.colours) private var colours

    var body: some View {
        NavigationStack {
            List {
                let places = notes.places(for: folder)
                if let first = places.first {
                    Section { place(first, "Top") }
                }
                Section {
                    ForEach(places.dropFirst()) { p in place(p, p.name) }
                } header: {
                    Text("After")
                }
            }
            .navigationTitle(FolderEdit.move(folder).title)
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(role: .cancel) { dismiss() } label: { Text("Cancel") }
                }
            }
            .accessibilityIdentifier("folder.places")
        }
    }

    private func place(_ p: FolderPlace, _ label: String) -> some View {
        Button {
            if !p.current { Task { await notes.move(folder, after: p.after) } }
            dismiss()
        } label: {
            HStack {
                Text(label).foregroundStyle(Color(colours.text))
                Spacer()
                if p.current { HearthIcon(name: "ic_check", size: 18).foregroundStyle(Color(colours.accent)) }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier("folder.place.\(p.after == 0 ? "top" : label)")
    }
}
