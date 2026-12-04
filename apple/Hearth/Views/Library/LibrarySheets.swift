// The Library's sheets: a file's shelves (tick a shelf to put it there,
// make a new one), the shelves managed (renamed, removed), and Add Books
// (Hearth's folders, showing only folders, EPUB books and PDFs).

import HearthCore
import HearthKit
import SwiftUI

/// The shelves a file is on, ticked; a new shelf made with it on.
struct ShelveSheet: View {
    let library: LibraryModel
    let book: LibraryBook
    @State private var name = ""
    @Environment(\.dismiss) private var dismiss

    /// The file as the shelf now has it (its shelves change here).
    private var current: LibraryBook { library.books.first { $0.fileId == book.fileId } ?? book }

    var body: some View {
        Form {
            Section {
                ForEach(library.shelves) { s in
                    let on = current.shelves.contains(s.id)
                    Button { Task { await library.shelve(current, on: s, !on) } } label: {
                        HStack {
                            Text(s.name)
                            Spacer()
                            if on { Image(systemName: "checkmark").foregroundStyle(.tint) }
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityAddTraits(on ? .isSelected : [])
                    .accessibilityIdentifier("shelve.\(s.name)")
                }
            }
            Section {
                HStack {
                    TextField("New shelf", text: $name)
                        .onSubmit(add)
                        .accessibilityIdentifier("shelve.new")
                    Button("Add", action: add)
                        .disabled(name.trimmingCharacters(in: .whitespaces).isEmpty)
                        .accessibilityIdentifier("shelve.add")
                }
            }
        }
        .navigationTitle(book.title)
        #if os(iOS)
        .navigationBarTitleDisplayMode(.inline)
        #endif
        .toolbar {
            ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } }
        }
    }

    private func add() {
        let n = name
        name = ""
        Task { await library.addShelf(n, putting: current) }
    }
}

/// The shelves: renamed by their field, removed by a swipe (their files
/// stay in the Library); a new one made at the foot.
struct ShelvesSheet: View {
    let library: LibraryModel
    @State private var name = ""
    @State private var removing: LibraryShelf?
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        Form {
            Section {
                ForEach(library.shelves) { s in
                    ShelfNameField(shelf: s) { new in Task { await library.renameShelf(s, to: new) } }
                        .swipeActions {
                            Button(role: .destructive) { removing = s } label: {
                                Label { Text("Remove") } icon: { Image("ic_delete") }
                            }
                        }
                        .contextMenu {
                            Button(role: .destructive) { removing = s } label: {
                                Label { Text("Remove Shelf") } icon: { Image("ic_delete") }
                            }
                        }
                }
            }
            Section {
                HStack {
                    TextField("New shelf", text: $name)
                        .onSubmit(add)
                        .accessibilityIdentifier("shelves.new")
                    Button("Add", action: add)
                        .disabled(name.trimmingCharacters(in: .whitespaces).isEmpty)
                }
            }
        }
        .navigationTitle("Shelves")
        #if os(iOS)
        .navigationBarTitleDisplayMode(.inline)
        #endif
        .toolbar {
            ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } }
        }
        .confirmationDialog(removing.map { "Remove the shelf \($0.name)?" } ?? "", isPresented: removingShown,
                            titleVisibility: .visible) {
            Button("Remove", role: .destructive) {
                if let s = removing { Task { await library.deleteShelf(s) } }
            }
        }
        .accessibilityIdentifier("shelves.sheet")
    }

    private var removingShown: Binding<Bool> {
        Binding(get: { removing != nil }, set: { if !$0 { removing = nil } })
    }

    private func add() {
        let n = name
        name = ""
        Task { await library.addShelf(n) }
    }
}

/// A shelf's name, renamed when the field is left or submitted.
private struct ShelfNameField: View {
    let shelf: LibraryShelf
    let rename: (String) -> Void
    @State private var name: String
    @FocusState private var focused: Bool

    init(shelf: LibraryShelf, rename: @escaping (String) -> Void) {
        self.shelf = shelf
        self.rename = rename
        _name = State(initialValue: shelf.name)
    }

    var body: some View {
        TextField("Shelf", text: $name)
            .focused($focused)
            .onSubmit { rename(name) }
            .onChange(of: focused) { if !focused, name != shelf.name { rename(name) } }
            .accessibilityIdentifier("shelves.name.\(shelf.name)")
    }
}

/// Add Books: Hearth's folders from the top, each folder opening in the
/// sheet's stack; an EPUB or PDF tapped is added and the sheet closes.
struct AddBookSheet: View {
    let library: LibraryModel
    let files: FilesModel
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            AddBookFolder(folder: files.folder("/"), files: files, choose: choose)
                .navigationDestination(for: String.self) { path in
                    AddBookFolder(folder: files.folder(path), files: files, choose: choose)
                }
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                }
        }
        #if os(macOS)
        .frame(minWidth: 420, minHeight: 480)
        #endif
    }

    private func choose(_ entry: FileEntry) {
        dismiss()
        Task { await library.add(entry) }
    }
}

/// One folder of Add Books: its folders, books and PDFs.
private struct AddBookFolder: View {
    let folder: FolderModel
    let files: FilesModel
    let choose: (FileEntry) -> Void
    @Environment(\.colours) private var colours

    var body: some View {
        List {
            ForEach(0..<folder.count, id: \.self) { i in
                if let e = folder.entry(at: i), e.isDir || LibraryModel.readable(e) {
                    if e.isDir {
                        NavigationLink(value: e.path) { label(e) }
                    } else {
                        Button { choose(e) } label: { label(e) }
                            .buttonStyle(.plain)
                            .accessibilityIdentifier("addbook.\(e.name)")
                    }
                }
            }
        }
        .navigationTitle(folder.name ?? "My files")
        #if os(iOS)
        .navigationBarTitleDisplayMode(.inline)
        #endif
        .task { await folder.refresh() }
    }

    private func label(_ e: FileEntry) -> some View {
        HStack(spacing: 12) {
            Thumbnail(entry: e, files: files, width: 32)
            Text(e.name).lineLimit(1).truncationMode(.middle)
            Spacer(minLength: 0)
        }
        .contentShape(Rectangle())
    }
}
