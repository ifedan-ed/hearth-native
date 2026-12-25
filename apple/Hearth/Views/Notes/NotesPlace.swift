// The Notes place. iPhone: as Apple Notes, the folders first (All Notes,
// each notebook and its sections, with their counts); a folder pushes its
// list, a note pushes over that, each with the system's back button and
// its swipe back. iPad and Mac: the shell's sidebar holds the folders
// (NotesSidebarItems); the detail shows the list beside the open note,
// the three columns of Apple Notes. New note, Quick Note and the
// shortcuts reach it through NoteRequests.

import HearthCore
import HearthKit
import SwiftUI

/// What the phone's Notes stack has over its folders.
enum NotesRoute: Hashable {
    /// A folder's list.
    case list(NotesScope)
    /// Every tag.
    case tags
    case note(String, fresh: Bool)
}

/// iPhone's Notes.
struct NotesPhone: View {
    let notes: NotesModel
    let account: AccountButton
    @State private var path: [NotesRoute] = []
    @State private var requests = NoteRequests.shared

    var body: some View {
        NavigationStack(path: $path) {
            NotesFolders(notes: notes, account: account, compose: { make(quick: false) },
                         open: { path.append(.list($0)) }, openTags: { path.append(.tags) })
            .navigationDestination(for: NotesRoute.self) { route in
                switch route {
                case .list(let scope):
                    // Kept on a folder that exists (a placeholder made on
                    // Hearth, or the folder deleted meanwhile).
                    let shown = notes.current(scope)
                    NotesList(notes: notes, scope: shown, account: account, pushed: true) { id, fresh in
                        path.append(.note(id, fresh: fresh))
                    }
                    .id(shown)
                case .tags:
                    NotesTags(notes: notes) { path.append(.list(.tag($0))) }
                case .note(let id, let fresh):
                    NoteScreen(id: id, notes: notes, fresh: fresh, openTag: { path.append(.list(.tag($0))) }) {
                        path.removeLast()
                    }
                }
            }
        }
        .modifier(NotesNotice(notes: notes))
        .modifier(FolderDialogs(notes: notes))
        .onChange(of: notes.toShow) {
            guard let scope = notes.toShow else { return }
            notes.toShow = nil
            path = [.list(scope)]
        }
        .onChange(of: requests.pending, initial: true) {
            switch requests.take() {
            case .new: make(quick: false)
            case .quick: make(quick: true)
            case .open(let id): path = [.note(id, fresh: false)]
            // Notes' list: All Notes over the folders (the list budget's
            // start, HEARTH_TEST_NOTE=list).
            case .show: path = [.list(.all)]
            case nil: break
            }
        }
    }

    /// A new note (or Quick Note) in the default folder (the core's: the
    /// last one a note was made in), opened over what is shown.
    private func make(quick: Bool) {
        Task {
            guard let id = await notes.newNote(quick: quick) else { return }
            if case .note = path.last { path.removeLast() }
            path.append(.note(id, fresh: true))
        }
    }
}

/// iPad's and the Mac's Notes detail: a folder's list beside the open note.
struct NotesSplit: View {
    let notes: NotesModel
    let scope: NotesScope
    /// The account's button (iPad).
    var account: AccountButton?
    @State private var open: String?
    @State private var fresh = false
    @State private var requests = NoteRequests.shared
    @Environment(\.colours) private var colours

    var body: some View {
        HStack(spacing: 0) {
            NotesList(notes: notes, scope: notes.current(scope), selection: $open, account: account) { id, isNew in
                fresh = isNew
                open = id
            }
            .frame(width: 340)
            Divider()
            Group {
                if let open {
                    NoteScreen(id: open, notes: notes, fresh: fresh, openTag: { notes.toShow = .tag($0) }) { self.open = nil }
                        .id(open)
                } else {
                    VStack(spacing: 12) {
                        HearthIcon(name: "ic_app_notes", size: 48)
                        Text("No Note Selected").font(.headline)
                    }
                    .foregroundStyle(Color(colours.muted))
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .background(Color(colours.page))
                }
            }
            .frame(minWidth: 0, maxWidth: .infinity)
        }
        .modifier(NotesNotice(notes: notes))
        .onChange(of: requests.pending, initial: true) {
            guard let r = requests.take(), r != .show else { return }
            if case .open(let id) = r {
                fresh = false
                open = id
                return
            }
            Task {
                guard let id = await notes.newNote(quick: r == .quick) else { return }
                fresh = true
                open = id
            }
        }
    }
}

/// The sidebar's Notes on iPad and the Mac: Notes (every note; New
/// Notebook in its context menu) and Tags, then each notebook and its
/// sections, with their counts and their changes in context menus.
struct NotesSidebarItems<Tag: Hashable>: View {
    let notes: NotesModel
    let name: String
    let selected: NotesScope?
    let tag: (NotesScope) -> Tag

    var body: some View {
        Label { Text(name) } icon: { Image(selected == nil ? "ic_app_notes" : "ic_app_notes_on") }
            .badge(notes.count(of: .all))
            .tag(tag(.all))
            .contextMenu {
                Button { notes.editing = .newNotebook } label: {
                    Label { Text("New Notebook") } icon: { Image("ic_folder_plus") }
                }
            }
            .accessibilityIdentifier("nav.notes")
        NotesSidebarTags(notes: notes, tag: tag)
        ForEach(notes.orderedBooks, id: \.id) { book in
            if book.diary, book.sections.count == 1, let days = book.sections.first {
                Label { Text(book.name) } icon: { Image("ic_app_calendar") }
                    .badge(notes.count(of: .section(days.id)))
                    .padding(.leading, 12)
                    .tag(tag(.section(days.id)))
                    .contextMenu { FolderMenu(notes: notes, folder: NoteFolder(kind: .notebook, id: book.id, name: book.name)) }
                    .accessibilityIdentifier("nav.notes.\(book.name)")
            } else {
                notebook(book)
            }
        }
    }

    /// A notebook's rows: itself, then its sections.
    @ViewBuilder private func notebook(_ book: NoteBookInfo) -> some View {
        Label { Text(book.name) } icon: { Image("ic_app_notes") }
            .badge(notes.count(of: .notebook(book.id)))
            .padding(.leading, 12)
            .tag(tag(.notebook(book.id)))
            .contextMenu { FolderMenu(notes: notes, folder: NoteFolder(kind: .notebook, id: book.id, name: book.name)) }
            .accessibilityIdentifier("nav.notes.\(book.name)")
        ForEach(book.sections, id: \.id) { s in
            Label { Text(s.name) } icon: { Image("ic_app_files") }
                .badge(notes.count(of: .section(s.id)))
                .padding(.leading, 28)
                .tag(tag(.section(s.id)))
                .contextMenu { FolderMenu(notes: notes, folder: NoteFolder(kind: .section, id: s.id, name: s.name)) }
                .accessibilityIdentifier("nav.notes.\(book.name).\(s.name)")
        }
    }
}

/// A short message from Notes at the foot (a file that could not be
/// stored, a note not deleted), shown once.
struct NotesNotice: ViewModifier {
    let notes: NotesModel

    func body(content: Content) -> some View {
        content.overlay(alignment: .bottom) {
            if let notice = notes.notice {
                Text(notice)
                    .padding(12)
                    .background(.bar, in: Capsule())
                    .padding(.bottom, 80)
                    .accessibilityIdentifier("notes.notice")
                    .task {
                        try? await Task.sleep(for: .seconds(4))
                        notes.noticeSeen()
                    }
            }
        }
    }
}
