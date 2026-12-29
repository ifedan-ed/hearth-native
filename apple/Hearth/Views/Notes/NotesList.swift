// Notes' lists as Apple Notes draws them: the folder's name as the large
// title with "N Notes" under it, the notes in rounded inset cards by date
// (Pinned, Today, Previous 7 Days, Previous 30 Days, months, years), each
// row its bold title, its time and first words in grey and its folder;
// search; New in the bar's trailing side before the account, where Files
// has its New (Maintainer: no floating round button). Swipes pin and delete;
// the context menu pins, moves, shares and deletes. The folders (the
// iPhone's first screen of Notes, as Apple Notes'): every note, then each
// notebook with its sections, with their counts; the Copilot at the bar's
// start, New Notebook, New (into the default folder) and the account at
// its end; each folder's changes in its context menu and swipes
// (NotesFolderEdits.swift).

import HearthCore
import HearthKit
import SwiftUI

/// A list of notes (a scope's), with search.
struct NotesList: View {
    let notes: NotesModel
    let scope: NotesScope
    /// The open note on iPad and the Mac (the row drawn selected).
    var selection: Binding<String?>?
    /// The account's button (Settings) in the bar, on iPhone and iPad.
    var account: AccountButton?
    /// Pushed over the folders (iPhone): the bar's start is the system's
    /// back button, and the Copilot stays on the folders' bar.
    var pushed = false
    /// Opens a note; `fresh` for one just made.
    let open: (_ id: String, _ fresh: Bool) -> Void
    @State private var query = ""
    @State private var moving: String?
    @Environment(\.colours) private var colours

    var body: some View {
        list
            .notesListStyle()
            .scrollContentBackground(.hidden)
            .background(Color(colours.pageBackground))
            .navigationTitle(notes.title(of: scope))
            #if os(iOS)
            .navigationBarTitleDisplayMode(.large)
            #endif
            .searchable(text: $query, prompt: "Search")
            .onChange(of: query) { notes.search(query) }
            .onSubmit(of: .search) { Task { await notes.askHearth(query.trimmingCharacters(in: .whitespaces)) } }
            .toolbar { bar }
            .overlay { if notes.count == 0 && !searching && !notes.loadingTag && notes.diary(of: scope) == nil { empty } }
            .refreshable { await notes.listPulled(scope) }
            .onAppear {
                notes.show(scope)
                notes.listShown()
            }
            .onDisappear { notes.listHidden() }
            .task(id: scope) { await notes.listOpened(scope) }
            .sheet(item: movingItem) { item in
                MoveNoteSheet(notes: notes) { section in Task { await notes.move(item.id, to: section) } }
                    .environment(\.colours, colours)
            }
            .accessibilityIdentifier("notes.list")
    }

    private var searching: Bool { !query.trimmingCharacters(in: .whitespaces).isEmpty }

    @ViewBuilder private var list: some View {
        if let selection {
            // The list clears its choice as the wide frame is taken down
            // (the phone closed): the open note stays.
            List(selection: Binding(get: { selection.wrappedValue }, set: { if let id = $0 { selection.wrappedValue = id } })) { content }
        } else {
            List { content }
        }
    }

    @ViewBuilder private var content: some View {
        if searching {
            Section {
                ForEach(notes.found, id: \.id) { row in self.row(row) }
            } header: {
                header("Notes")
            }
        } else if notes.showsDiary {
            DiaryList(notes: notes, selected: selection?.wrappedValue, open: { open($0, false) }) { row($0) }
        } else {
            ForEach(notes.groups) { group in
                Section {
                    ForEach(group.rows, id: \.id) { row in
                        self.row(row)
                            .onAppear { if row.id == notes.groups.last?.rows.last?.id { notes.more() } }
                    }
                } header: {
                    header(group.title)
                } footer: {
                    // The count at the list's foot, as Apple Notes shows it.
                    if group.id == notes.groups.last?.id, notes.count > 0 {
                        Text(NoteFormat.count(notes.count))
                            .font(.footnote)
                            .foregroundStyle(Color(colours.muted))
                            .frame(maxWidth: .infinity)
                            .padding(.top, 12)
                            .accessibilityIdentifier("notes.count")
                    }
                }
            }
        }
    }

    private func header(_ title: String) -> some View {
        Text(title)
            .font(.title3.bold())
            .foregroundStyle(Color(colours.text))
            .textCase(nil)
            .padding(.leading, -4)
            .accessibilityAddTraits(.isHeader)
    }

    private func row(_ row: NoteRow) -> some View {
        Button { open(row.id, false) } label: {
            NoteRowView(row: row, format: notes.format, place: notes.showsSection ? notes.place(of: row) : nil)
        }
        .buttonStyle(.plain)
        .tag(row.id)
        .listRowBackground(Color(NotesLook.card(colours)))
        // Towards the end: pins; in Quick Notes it files the capture into
        // a notebook instead (one swipe out of the inbox).
        .swipeActions(edge: .leading) {
            if notes.inInbox(row) {
                Button { moving = row.id } label: {
                    Label { Text("Move") } icon: { Image("ic_note_move") }
                }
                .tint(Color(colours.folder))
            } else {
                Button { notes.pin(row.id, !row.pinned) } label: {
                    Label { Text(row.pinned ? "Unpin" : "Pin") } icon: { Image(row.pinned ? "ic_note_unpin" : "ic_note_pin") }
                }
                .tint(Color(colours.accent))
            }
        }
        .swipeActions(edge: .trailing) {
            // Deleted at once, as Apple Notes and Hearth's Android app do
            // (the note goes to Hearth's trash). A question asked first
            // came up as a bubble at the top of the screen, away from the
            // row: left unanswered, nothing was deleted.
            Swipe.delete { Task { await notes.delete(row.id) } }
                .accessibilityIdentifier("notes.delete")
            Button { moving = row.id } label: {
                Label { Text("Move") } icon: { Image("ic_note_move") }
            }
            .tint(Color(colours.folder))
        }
        .contextMenu {
            Button { notes.pin(row.id, !row.pinned) } label: {
                Label { Text(row.pinned ? "Unpin Note" : "Pin Note") } icon: { Image(row.pinned ? "ic_note_unpin" : "ic_note_pin") }
            }
            Button { moving = row.id } label: {
                Label { Text("Move to Folder") } icon: { Image("ic_note_move") }
            }
            ShareLink(item: notes.format.name(row) + (row.snippet.isEmpty ? "" : "\n" + row.snippet)) {
                Label { Text("Share") } icon: { Image("ic_share") }
            }
            Divider()
            Button(role: .destructive) { Task { await notes.delete(row.id) } } label: {
                Label { Text("Delete") } icon: { Image("ic_delete") }
            }
        }
        .accessibilityIdentifier("note.row.\(row.title)")
    }

    /// The bar: back to the folders at the start (iPhone, the system's),
    /// or the Copilot (iPad, the Mac); New and the account at the end, as
    /// Files' bar holds New and the account.
    @ToolbarContentBuilder private var bar: some ToolbarContent {
        if !pushed { CopilotToolbarButton() }
        ToolbarItem(placement: .primaryAction) { QuickCaptureButton(notes: notes) }
        ToolbarItem(placement: .primaryAction) { compose }
        #if os(iOS)
        if let account {
            SettingsButton(shown: account.shown, account: account.account)
        }
        #endif
    }

    private var compose: some View {
        NewNoteButton {
            Task { if let id = await notes.newNote(section: notes.section(for: scope)) { open(id, true) } }
        }
    }

    private var empty: some View {
        VStack(spacing: 12) {
            HearthIcon(name: "ic_app_notes", size: 48)
            Text("No Notes").font(.headline)
        }
        .foregroundStyle(Color(colours.muted))
        .accessibilityIdentifier("notes.empty")
    }

    private var movingItem: Binding<DrawingItem?> {
        Binding(get: { moving.map(DrawingItem.init) }, set: { moving = $0?.src })
    }
}

/// The account's button in Notes' bar: whose it is and the shell's
/// Settings switch.
struct AccountButton {
    let account: Account
    let shown: Binding<Bool>
}

/// A row: the bold title; the time and first words in grey; the folder.
struct NoteRowView: View {
    let row: NoteRow
    let format: NoteFormat
    /// Its folder's name, in a list of more than one folder's pages.
    let place: String?
    @Environment(\.colours) private var colours

    var body: some View {
        let detail = format.detail(row)
        VStack(alignment: .leading, spacing: 3) {
            Text(format.name(row))
                .font(.headline)
                .foregroundStyle(Color(colours.text))
                // A diary's day is never cut short: its number is in the
                // middle of the date.
                .lineLimit(row.day == nil ? 1 : 3)
            HStack(spacing: 8) {
                Text(detail.stamp).layoutPriority(1)
                Text(detail.snippet).lineLimit(1)
            }
            .font(.subheadline)
            .foregroundStyle(Color(colours.muted))
            if let place {
                HStack(spacing: 4) {
                    HearthIcon(name: "ic_app_files", size: 15)
                    Text(place).lineLimit(1)
                }
                .font(.subheadline)
                .foregroundStyle(Color(colours.muted))
            }
        }
        .padding(.vertical, 6)
        .frame(maxWidth: .infinity, alignment: .leading)
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
    }
}

/// The folders: All Notes and Tags, then each notebook and its sections,
/// with how many notes each holds.
struct NotesFolders: View {
    let notes: NotesModel
    /// The account's button (Settings) in the bar.
    let account: AccountButton
    /// New note: made in the default folder and opened.
    let compose: () -> Void
    let open: (NotesScope) -> Void
    /// Shows every tag.
    let openTags: () -> Void
    @Environment(\.colours) private var colours

    var body: some View {
        List {
            Section {
                folder(.all, "All Notes", icon: "ic_app_notes")
                NotesFolderRow(name: "Tags", icon: "ic_task_label", count: notes.tags.count, open: openTags)
            }
            ForEach(notes.orderedBooks, id: \.id) { book in
                if book.diary, book.sections.count == 1, let days = book.sections.first {
                    // A diary is one row: its one section is all of it.
                    Section {
                        folder(.section(days.id), book.name, icon: "ic_app_calendar")
                            .folderActions(notes, NoteFolder(kind: .notebook, id: book.id, name: book.name))
                    }
                } else {
                    notebook(book)
                }
            }
        }
        .notesListStyle()
        .scrollContentBackground(.hidden)
        .background(Color(colours.pageBackground))
        .navigationTitle("Folders")
        #if os(iOS)
        .navigationBarTitleDisplayMode(.large)
        #endif
        .toolbar {
            CopilotToolbarButton()
            ToolbarItem(placement: .primaryAction) {
                Button { notes.editing = .newNotebook } label: { Image("ic_folder_plus") }
                    .accessibilityLabel("New Notebook")
                    .accessibilityIdentifier("notes.folders.new")
            }
            ToolbarItem(placement: .primaryAction) { QuickCaptureButton(notes: notes) }
            ToolbarItem(placement: .primaryAction) { NewNoteButton(action: compose) }
            #if os(iOS)
            SettingsButton(shown: account.shown, account: account.account)
            #endif
        }
        .task { await notes.refreshIfStale() }
        .onAppear { notes.listShown() }
        .onDisappear { notes.listHidden() }
        .accessibilityIdentifier("notes.folders")
    }

    /// A notebook's rows: every page of it, then its sections.
    private func notebook(_ book: NoteBookInfo) -> some View {
        Section {
            folder(.notebook(book.id), "All in \(book.name)", icon: "ic_app_notes")
                .folderActions(notes, NoteFolder(kind: .notebook, id: book.id, name: book.name))
            ForEach(book.sections, id: \.id) { s in
                folder(.section(s.id), s.name, icon: "ic_app_files")
                    .folderActions(notes, NoteFolder(kind: .section, id: s.id, name: s.name))
            }
        } header: {
            Text(book.name)
                .font(.title3.bold())
                .foregroundStyle(Color(colours.text))
                .textCase(nil)
                .padding(.leading, -4)
        }
    }

    private func folder(_ scope: NotesScope, _ name: String, icon: String) -> some View {
        NotesFolderRow(name: name, icon: icon, count: notes.count(of: scope)) { open(scope) }
    }
}

/// A row of the folders or the tags: its icon, name and count.
struct NotesFolderRow: View {
    let name: String
    let icon: String
    let count: Int
    let open: () -> Void
    @Environment(\.colours) private var colours

    var body: some View {
        Button(action: open) {
            HStack(spacing: 12) {
                HearthIcon(name: icon, size: 22).foregroundStyle(Color(colours.accent))
                Text(name).foregroundStyle(Color(colours.text))
                Spacer()
                Text("\(count)").foregroundStyle(Color(colours.muted))
                HearthIcon(name: "ic_chevron_right", size: 16).foregroundStyle(Color(colours.muted))
            }
            .frame(minHeight: 36)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .listRowBackground(Color(NotesLook.card(colours)))
        .accessibilityIdentifier("notes.folder.\(name)")
    }
}

/// The lists' colours: white cards on the grey page in light; in dark,
/// Fluent's quiet step up (#1f1f1f) on the page (docs/design.md, Tokens).
enum NotesLook {
    static func card(_ c: HearthColours) -> ThemedRGB {
        ThemedRGB(light: c.surface.light, dark: c.fill.dark)
    }
}

extension View {
    /// Rounded inset cards on iPhone and iPad; the Mac's inset list.
    @ViewBuilder func notesListStyle() -> some View {
        #if os(iOS)
        listStyle(.insetGrouped)
        #else
        listStyle(.inset)
        #endif
    }
}
