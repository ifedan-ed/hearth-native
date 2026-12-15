// The Library (docs/plans/native-everything.md, section 3), drawn the way
// Apple's Books draws a library: a large title, search, a picker for All,
// Books and PDFs, the shelves as chips, Continue reading's covers on top,
// then each file's row (cover, title, author, how far, kept offline).
// Long press and swipes shelve, keep offline, show in Files and remove;
// "+" adds a book or PDF from Hearth; the bar's shelf button manages the
// shelves. Everything is drawn from the device first (LibraryModel), then
// brought up to date from Hearth.

import HearthCore
import HearthKit
import SwiftUI

extension LibraryBook: @retroactive Identifiable {
    public var id: Int64 { fileId }
}

extension LibraryShelf: @retroactive Identifiable {}

/// The Library's shelf.
struct LibraryScreen: View {
    @Bindable var library: LibraryModel
    /// The account's button (Settings) in the bar, on iPhone and iPad.
    var account: AccountButton?
    @Environment(AppModel.self) private var app
    @Environment(\.colours) private var colours
    @State private var shelving: LibraryBook?
    @State private var managing = false
    @State private var adding = false
    @State private var removing: LibraryBook?
    private let format = LibraryFormat()

    var body: some View {
        List {
            filters
            if !library.continueReading.isEmpty {
                Section {
                    ContinueShelf(library: library, books: library.continueReading, open: open)
                        .listRowInsets(EdgeInsets())
                        .listRowBackground(Color.clear)
                        .listRowSeparator(.hidden)
                } header: {
                    header("Continue reading")
                }
            }
            Section {
                ForEach(library.shown) { book in
                    row(book)
                        // The first row drawn ends the shelf's budget.
                        .onAppear { if book.fileId == library.shown.first?.fileId { library.rowsShown() } }
                }
            } header: {
                if !library.continueReading.isEmpty, !library.shown.isEmpty { header("Library") }
            }
        }
        .listStyle(.plain)
        .scrollContentBackground(.hidden)
        .background(Color(colours.page))
        .navigationTitle("Library")
        #if os(iOS)
        .navigationBarTitleDisplayMode(.large)
        #endif
        .searchable(text: $library.query, prompt: "Search")
        .toolbar { bar }
        .overlay { if library.isEmpty { empty } }
        .overlay(alignment: .bottom) { notice }
        .refreshable { await library.refresh() }
        .task {
            await library.appeared()
            #if os(iOS)
            // The book most likely opened next, readied while one looks.
            ReaderPrep.prepare(library.continueReading.first, core: app.core)
            #endif
            await openForBudget()
        }
        .sheet(item: $shelving) { book in
            NavigationStack { ShelveSheet(library: library, book: book) }
                .environment(\.colours, colours)
                .presentationDetents([.medium, .large])
        }
        .sheet(isPresented: $managing) {
            NavigationStack { ShelvesSheet(library: library) }
                .environment(\.colours, colours)
                .presentationDetents([.medium, .large])
        }
        .sheet(isPresented: $adding) {
            if let files = app.files {
                AddBookSheet(library: library, files: files)
                    .environment(\.colours, colours)
            }
        }
        .confirmationDialog(removing.map { "Remove \($0.title) from the Library?" } ?? "", isPresented: removingShown,
                            titleVisibility: .visible) {
            Button("Remove from Library", role: .destructive) {
                if let b = removing { Task { await library.remove(b) } }
            }
            .accessibilityIdentifier("library.remove.confirm")
        }
        .accessibilityIdentifier("library.list")
    }

    /// The picker and the shelves' chips, under the title.
    private var filters: some View {
        VStack(alignment: .leading, spacing: 10) {
            Picker("Show", selection: $library.kind) {
                ForEach(LibraryModel.Kind.allCases, id: \.self) { k in
                    Text(k.title).tag(k).accessibilityIdentifier("library.kind.\(k.rawValue)")
                }
            }
            .pickerStyle(.segmented)
            .accessibilityIdentifier("library.kind")
            if !library.shelves.isEmpty {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 8) {
                        ShelfChip(title: "All shelves", on: library.shelf == nil) { library.shelf = nil }
                            .accessibilityIdentifier("library.shelf.all")
                        ForEach(library.shelves) { s in
                            ShelfChip(title: s.name, on: library.shelf == s.id) { library.shelf = s.id }
                                .accessibilityIdentifier("library.shelf.\(s.name)")
                        }
                    }
                }
            }
        }
        .listRowSeparator(.hidden)
        .listRowBackground(Color.clear)
    }

    private func header(_ title: String) -> some View {
        Text(title)
            .font(.title3.bold())
            .foregroundStyle(Color(colours.text))
            .textCase(nil)
            .accessibilityAddTraits(.isHeader)
    }

    private func row(_ book: LibraryBook) -> some View {
        Button { open(book) } label: {
            BookRow(library: library, book: book, subline: format.subline(book), offline: library.offline.contains(book.fileId))
        }
        .buttonStyle(.plain)
        .listRowBackground(Color(colours.page))
        .swipeActions(edge: .leading) {
            Button { Task { await library.keepOffline(book, !library.offline.contains(book.fileId)) } } label: {
                Label { Text(library.offline.contains(book.fileId) ? "Remove Download" : "Keep Offline") } icon: {
                    Image(library.offline.contains(book.fileId) ? "ic_remove_download" : "ic_make_offline")
                }
            }
            .tint(Color(colours.accent))
        }
        .swipeActions(edge: .trailing) {
            Button(role: .destructive) { removing = book } label: {
                Label { Text("Remove") } icon: { Image("ic_delete") }
            }
            Button { shelving = book } label: {
                Label { Text("Shelves") } icon: { Image("ic_shelf") }
            }
            .tint(Color(colours.folder))
        }
        .contextMenu { menu(book) }
        .accessibilityIdentifier("library.row.\(book.title)")
    }

    /// A file's menu: the same items as its swipes, and Show in Files.
    @ViewBuilder private func menu(_ book: LibraryBook) -> some View {
        Button { shelving = book } label: {
            Label { Text("Shelves") } icon: { Image("ic_shelf") }
        }
        let kept = library.offline.contains(book.fileId)
        Button { Task { await library.keepOffline(book, !kept) } } label: {
            Label { Text(kept ? "Remove Download" : "Keep Offline") } icon: { Image(kept ? "ic_remove_download" : "ic_make_offline") }
        }
        .accessibilityIdentifier("library.offline")
        Button { app.showInFiles(book.path) } label: {
            Label { Text("Show in Files") } icon: { Image("ic_app_files") }
        }
        Divider()
        Button(role: .destructive) { removing = book } label: {
            Label { Text("Remove from Library") } icon: { Image("ic_delete") }
        }
        .accessibilityIdentifier("library.remove")
    }

    /// The bar: Shelves and Add, then the account (iPhone and iPad).
    @ToolbarContentBuilder private var bar: some ToolbarContent {
        ToolbarItem(placement: .primaryAction) {
            Button { managing = true } label: {
                Label { Text("Shelves") } icon: { Image("ic_shelf") }
            }
            .accessibilityIdentifier("library.shelves")
        }
        ToolbarItem(placement: .primaryAction) {
            Button { adding = true } label: {
                Label { Text("Add Books") } icon: { Image("ic_book_add") }
            }
            .accessibilityIdentifier("library.add")
        }
        #if os(iOS)
        if let account {
            SettingsButton(shown: account.shown, account: account.account)
        }
        #endif
    }

    private var empty: some View {
        VStack(spacing: 12) {
            HearthIcon(name: "ic_app_library", size: 48)
            Text(library.emptyText).font(.headline)
            if library.shelf == nil, library.query.isEmpty {
                Button("Add Books") { adding = true }
                    .accessibilityIdentifier("library.empty.add")
            }
        }
        .foregroundStyle(Color(colours.muted))
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("library.empty")
        .onAppear { library.rowsShown() }
    }

    @ViewBuilder private var notice: some View {
        if let text = library.notice {
            Text(text)
                .padding(12)
                .background(.bar, in: Capsule())
                .padding()
                .task {
                    try? await Task.sleep(for: .seconds(4))
                    library.noticeSeen()
                }
        }
    }

    private var removingShown: Binding<Bool> {
        Binding(get: { removing != nil }, set: { if !$0 { removing = nil } })
    }

    private func open(_ book: LibraryBook) {
        Task { await BookOpener.open(book, app: app) }
    }

    /// Test builds (HEARTH_TEST_LIBRARY=ID or ID:jump, the book open's
    /// budget): the book opened from the shelf a second after it is up, as
    /// a tap would, the shelf having readied it meanwhile.
    private func openForBudget() async {
        guard let id = LaunchSettings.testBook else { return }
        try? await Task.sleep(for: .seconds(1))
        await BookOpener.openBook(fileId: id, title: "", app: app)
    }
}

/// A shelf's chip: filled when chosen.
struct ShelfChip: View {
    let title: String
    let on: Bool
    let action: () -> Void
    @Environment(\.colours) private var colours

    var body: some View {
        Button(action: action) {
            Text(title)
                .font(.subheadline.weight(on ? .semibold : .regular))
                .padding(.horizontal, 14)
                .padding(.vertical, 7)
                .foregroundStyle(Color(on ? colours.accentSoftText : colours.text))
                .background(Color(on ? colours.accentSoft : colours.fill), in: Capsule())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}
