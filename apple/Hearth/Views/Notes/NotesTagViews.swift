// Every tag with its number of pages: a screen under the folders on
// iPhone, rows under Notes in the sidebar on iPad and the Mac. A tag opens
// its pages as a folder does; Rename is in its menu and its swipe.

import HearthCore
import HearthKit
import SwiftUI

/// iPhone's list of tags.
struct NotesTags: View {
    let notes: NotesModel
    /// Shows a tag's pages.
    let open: (String) -> Void
    @Environment(\.colours) private var colours

    var body: some View {
        List {
            ForEach(notes.tags, id: \.tag) { t in
                NotesFolderRow(name: "#\(t.tag)", icon: "ic_task_label", count: Int(t.count)) { open(t.tag) }
                    .contextMenu { TagMenu(notes: notes, tag: t.tag) }
                    .swipeActions(edge: .leading) { TagMenu(notes: notes, tag: t.tag) }
            }
        }
        .notesListStyle()
        .scrollContentBackground(.hidden)
        .background(Color(colours.pageBackground))
        .navigationTitle("Tags")
        #if os(iOS)
        .navigationBarTitleDisplayMode(.large)
        #endif
        .overlay {
            if notes.tags.isEmpty {
                VStack(spacing: 12) {
                    HearthIcon(name: "ic_task_label", size: 48)
                    Text("No tags yet").font(.headline)
                }
                .foregroundStyle(Color(colours.muted))
                .accessibilityIdentifier("notes.tags.empty")
            }
        }
        .refreshable { await notes.refresh() }
        .task { await notes.refreshIfStale() }
        .onAppear { notes.listShown() }
        .onDisappear { notes.listHidden() }
        .accessibilityIdentifier("notes.tags")
    }
}

/// The sidebar's Tags: closed until asked for, as there may be many.
struct NotesSidebarTags<Tag: Hashable>: View {
    let notes: NotesModel
    let tag: (NotesScope) -> Tag
    @State private var open = false

    var body: some View {
        DisclosureGroup(isExpanded: $open) {
            if notes.tags.isEmpty {
                Text("No tags yet")
                    .foregroundStyle(.secondary)
                    .accessibilityIdentifier("nav.notes.tags.empty")
            }
            ForEach(notes.tags, id: \.tag) { t in
                Text("#\(t.tag)")
                    .badge(Int(t.count))
                    .tag(tag(.tag(t.tag)))
                    .contextMenu { TagMenu(notes: notes, tag: t.tag) }
                    .accessibilityIdentifier("nav.notes.tag.\(t.tag)")
            }
        } label: {
            Label { Text("Tags") } icon: { Image("ic_task_label") }
                .padding(.leading, 12)
                .accessibilityIdentifier("nav.notes.tags")
        }
    }
}

/// What can be done to a tag: another name.
struct TagMenu: View {
    let notes: NotesModel
    let tag: String

    var body: some View {
        Button { notes.editing = .renameTag(tag) } label: {
            Label { Text("Rename") } icon: { Image("ic_edit") }
        }
        .accessibilityIdentifier("tag.rename")
    }
}

/// A tag's new name, with the pages it is on and the tag it would join.
struct RenameTagSheet: View {
    let notes: NotesModel
    let tag: String
    @State private var name: String
    @FocusState private var typing: Bool
    @Environment(\.dismiss) private var dismiss

    init(notes: NotesModel, tag: String) {
        self.notes = notes
        self.tag = tag
        _name = State(initialValue: tag)
    }

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    TextField("Name", text: $name)
                        .focused($typing)
                        .autocorrectionDisabled()
                        #if os(iOS)
                        .textInputAutocapitalization(.never)
                        #endif
                        .onSubmit(rename)
                        .accessibilityIdentifier("tag.name")
                } footer: {
                    Text(notes.renaming(tag, to: name))
                        .accessibilityIdentifier("tag.pages")
                }
            }
            .formStyle(.grouped)
            .navigationTitle(FolderEdit.renameTag(tag).title)
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #else
            .frame(minWidth: 360, minHeight: 180)
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(role: .cancel) { dismiss() } label: { Text("Cancel") }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Rename", action: rename)
                        .disabled(unchanged)
                        .accessibilityIdentifier("tag.name.save")
                }
            }
            .onAppear { typing = true }
        }
        .presentationDetents([.medium, .large])
    }

    /// Nothing typed, or the name it has.
    private var unchanged: Bool {
        let typed = name.trimmingCharacters(in: .whitespaces)
        return typed.isEmpty || typed == tag
    }

    private func rename() {
        guard !unchanged else { return }
        let typed = name
        Task { await notes.rename(tag: tag, to: typed) }
        dismiss()
    }
}
