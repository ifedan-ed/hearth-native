// What can be done with a file or folder, in one place for every list
// (folders, places, search): the menu's items, and the sheets, alerts and
// viewers they open. One Presenter per Files stack holds what is open.

import HearthCore
import HearthKit
import Observation
import QuickLook
import SwiftUI
import UniformTypeIdentifiers

/// What a Files stack has open: one at a time each.
@MainActor
@Observable
final class Presenter {
    var renaming: FileEntry?
    var newName = ""
    var moving: FileEntry?
    /// An item whose copy's folder is being picked.
    var copying: FileEntry?
    var sharing: FileEntry?
    var deleting: FileEntry?
    /// A file shown in Quick Look.
    var previewing: URL?
    /// A copy to save elsewhere (Save to Files, Downloads on the Mac).
    var exporting: ExportedFile?
    /// The transfers sheet.
    var transfersShown = false
    /// What is typed in Files' search (kept as the frame changes).
    @ObservationIgnored var filesQuery = ""
    /// Hearth's notifications (the bar's bell).
    var notificationsShown = false
    /// A new folder's name, while its alert is up.
    var newFolderIn: String?
    /// The pickers of New (NewPresentations): the folder each uploads into
    /// while it is up.
    var photosInto: String?
    var filesInto: String?
    var cameraInto: String?
    /// The document camera, scanning into this folder while it is up.
    var scanInto: String?
    /// A scan made, waiting for its name and folder (ScanSaveView).
    var scanned: ScannedPages?
    /// New's "New note": set by the shell when the account has Notes (it
    /// shows Notes with a new page); nil hides the choice.
    @ObservationIgnored var newNote: (@MainActor () -> Void)?
    /// New's "Quick capture": Notes' model, set by the shell with New
    /// note (nil hides the choice); `capturing` shows its sheet.
    @ObservationIgnored var notes: NotesModel?
    var capturing = false
    /// A text file open in the app's editor (New text file, a .txt
    /// opened from a list).
    var editingText: TextFileModel?
    /// New's documents: the format new ones are made in, set by the shell
    /// when the account has Office (nil hides the choices).
    @ObservationIgnored var officeFormat: String?
    /// A new document's sheet, while it is up.
    var newDocument: NewDocumentModel?
    /// A new Typst document's sheet, while it is up.
    var newTypst: NewTypstModel?
}

/// A copy handed to the system's file mover.
struct ExportedFile: Identifiable {
    let url: URL
    var id: URL { url }
}

/// The menu of an item: the same items wherever it is shown.
struct ItemMenu: View {
    let entry: FileEntry
    let files: FilesModel
    /// Handed in: a menu's items are drawn by the system's menu, which on
    /// the Mac does not carry the stack's environment.
    let presenter: Presenter
    let app: AppModel

    var body: some View {
        if !entry.isDir {
            Button("Open", systemImage: "eye") { Task { await openEntry(entry, files: files, presenter: presenter, app: app) } }
                .accessibilityIdentifier("action.open")
        }
        // Read, for a PDF (the web's PDF screen has the same): it joins
        // the Library and opens, as the Library's Add does. A book needs
        // none: opening it is reading it.
        if entry.isPdf, let library = app.library {
            Button {
                Task {
                    await library.add(entry)
                    // To read, as from the Library.
                    app.openPdf(entry, reading: true)
                }
            } label: { Label { Text("Read") } icon: { Image("ic_app_library") } }
                .accessibilityIdentifier("action.read")
        }
        if entry.mayShare || entry.mayChange {
            Button("Share", systemImage: "person.crop.circle.badge.plus") { presenter.sharing = entry }
                .accessibilityIdentifier("action.share")
        }
        Button(entry.favourite ? "Remove from favourites" : "Add to favourites",
               systemImage: entry.favourite ? "star.slash" : "star") {
            Task { await files.setFavourite(entry, !entry.favourite) }
        }
        .accessibilityIdentifier("action.favourite")
        // Kept, or on its way: either is undone by Remove download.
        let kept = entry.onDevice == .kept || entry.onDevice == .fetching
        Button(kept ? "Remove download" : "Make available offline",
               systemImage: kept ? "icloud.slash" : "arrow.down.circle") {
            Task { await files.keepOffline(entry, !kept) }
        }
        .accessibilityIdentifier("action.offline")
        if !entry.isDir {
            Button(Self.saveLabel, systemImage: "square.and.arrow.down") {
                Task { await export(entry) }
            }
            .accessibilityIdentifier("action.save")
        }
        // A copy only reads the item: the folder picked says whether one
        // may add to it.
        Button("Copy", systemImage: "doc.on.doc") { presenter.copying = entry }
            .accessibilityIdentifier("action.copy")
        if entry.mayDelete {
            Divider()
            Button("Rename", systemImage: "pencil") {
                presenter.newName = entry.name
                presenter.renaming = entry
            }
            .accessibilityIdentifier("action.rename")
            Button("Move", systemImage: "folder") { presenter.moving = entry }
                .accessibilityIdentifier("action.move")
            Button("Delete", systemImage: "trash", role: .destructive) { presenter.deleting = entry }
                .accessibilityIdentifier("action.delete")
        }
    }

    static var saveLabel: String {
        #if os(macOS)
        "Download"
        #else
        "Save to Files"
        #endif
    }

    /// A copy outside the core's folder for the system's file mover (which
    /// moves what it is given).
    private func export(_ entry: FileEntry) async {
        guard let local = await files.localCopy(entry) else { return }
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
        do {
            try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            // Under the copy's own name: the core has made Hearth's name
            // one plain file name (a name from Hearth is never joined into
            // a path as sent).
            let copy = dir.appendingPathComponent(local.lastPathComponent)
            try FileManager.default.copyItem(at: local, to: copy)
            presenter.exporting = ExportedFile(url: copy)
        } catch {
            files.notice = error.localizedDescription
        }
    }
}

/// Opens a file: the app's text editor (.txt, Markdown), Quick Look, the PDF
/// screen, the app's reader for books (BookOpener), or Hearth's web
/// screens (office and Typst documents).
@MainActor
func openEntry(_ entry: FileEntry, files: FilesModel, presenter: Presenter, app: AppModel) async {
    // A text file in the app's editor, as New text file opens one.
    if entry.isPlainText || entry.isMarkdown {
        presenter.editingText = TextFileModel(entry: entry, files: files)
        return
    }
    switch await files.open(entry) {
    case .preview(let url, _): presenter.previewing = url
    case .pdf(let entry): app.openPdf(entry)
    case .web(let path, let title):
        // In the page kept for opens when there is one; otherwise a page of its own.
        if let kept = KeptOffice.current, await kept.open(path, title: title) { return }
        await app.openWeb(path, title: title)
    case .book(let fileId, let title): await BookOpener.openBook(fileId: fileId, title: title, app: app)
    case nil: break
    }
}

/// The sheets, alerts and viewers of a stack's Presenter.
struct ItemPresentations: ViewModifier {
    let files: FilesModel
    @Bindable var presenter: Presenter
    @Environment(AppModel.self) private var app

    func body(content: Content) -> some View {
        content
            .modifier(NewPresentations(files: files, presenter: presenter))
            .sheet(item: $presenter.newDocument) { model in
                NewDocumentSheet(model: model) { presenter.newDocument = nil }
            }
            .sheet(item: $presenter.newTypst) { model in
                NewTypstSheet(model: model) { presenter.newTypst = nil }
            }
            .sheet(item: $presenter.editingText) { model in
                TextFileEditor(model: model) { presenter.editingText = nil }
            }
            .quickLookPreview($presenter.previewing)
            #if os(iOS)
            .modifier(StepsAside(shown: presenter.previewing != nil) { presenter.previewing = nil })
            #endif
            .sheet(item: $presenter.renaming) { entry in
                RenameSheet(entry: entry, name: $presenter.newName, files: files)
            }
            // One alert for two questions: several alerts on one view
            // left the Mac's delete question unshown.
            .alert(promptTitle, isPresented: prompting) {
                if presenter.deleting != nil {
                    Button("Delete", role: .destructive) {
                        if let e = presenter.deleting { Task { await files.delete(e) } }
                    }
                    .accessibilityIdentifier("delete.confirm")
                } else {
                    TextField("Name", text: $presenter.newName)
                        .accessibilityIdentifier("newfolder.field")
                    Button("Create") {
                        if let dir = presenter.newFolderIn {
                            Task { await files.makeFolder(in: dir, name: presenter.newName) }
                        }
                    }
                    .accessibilityIdentifier("newfolder.confirm")
                }
                Button("Cancel", role: .cancel) {}
            }
            .sheet(item: $presenter.moving) { entry in
                MoveSheet(entry: entry, files: files, presenter: presenter, copy: false)
            }
            .sheet(item: $presenter.copying) { entry in
                MoveSheet(entry: entry, files: files, presenter: presenter, copy: true)
            }
            .sheet(item: $presenter.sharing) { entry in
                NavigationStack { SharingView(model: files.sharing(entry), files: files, presenter: presenter) }
                #if os(macOS)
                    .frame(minWidth: 460, minHeight: 480)
                #endif
            }
            .sheet(isPresented: $presenter.notificationsShown) {
                if let bell = app.bell {
                    NavigationStack { NotificationsView(bell: bell) }
                    #if os(macOS)
                        .frame(minWidth: 460, minHeight: 420)
                    #endif
                }
            }
            .sheet(isPresented: $presenter.transfersShown) {
                NavigationStack { TransfersView(model: files.transfers) }
                #if os(macOS)
                    .frame(minWidth: 460, minHeight: 360)
                #endif
            }
            .fileMover(isPresented: Binding(get: { presenter.exporting != nil }, set: { if !$0 { presenter.exporting = nil } }),
                       file: presenter.exporting?.url) { _ in presenter.exporting = nil }
    }

    /// The alert's title: delete or a new folder.
    private var promptTitle: String {
        if let e = presenter.deleting { return "Delete \(e.name)?" }
        return "New folder"
    }

    /// Closing the alert clears its pending question.
    private var prompting: Binding<Bool> {
        Binding(
            get: { presenter.deleting != nil || presenter.newFolderIn != nil },
            set: {
                if !$0 {
                    presenter.deleting = nil
                    presenter.newFolderIn = nil
                }
            })
    }
}

/// A regular text field lets Rename set its selection on first focus.
/// The full name remains editable, including the extension.
private struct RenameSheet: View {
    let entry: FileEntry
    @Binding var name: String
    let files: FilesModel
    @Environment(\.dismiss) private var dismiss
    @FocusState private var focused: Bool
    @State private var selection: TextSelection?
    @State private var selected = false

    var body: some View {
        NavigationStack {
            TextField("Name", text: $name, selection: $selection)
                .textFieldStyle(.roundedBorder)
                .focused($focused)
                .onChange(of: focused) { _, hasFocus in
                    guard hasFocus, !selected, name == entry.name else { return }
                    selected = true
                    selection = TextSelection(range: entry.renameSelection)
                }
                .accessibilityIdentifier("rename.field")
                .submitLabel(.done)
                .onSubmit(confirm)
                .padding()
                .navigationTitle("Rename")
                #if os(iOS)
                .navigationBarTitleDisplayMode(.inline)
                #endif
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                    ToolbarItem(placement: .confirmationAction) {
                        Button("Rename", action: confirm).accessibilityIdentifier("rename.confirm")
                    }
                }
                .onAppear { focused = true }
        }
        #if os(iOS)
        .presentationDetents([.height(150), .medium])
        #else
        .frame(minWidth: 380, minHeight: 140)
        #endif
    }

    private func confirm() {
        let value = name
        dismiss()
        Task { await files.rename(entry, to: value) }
    }
}

extension FileEntry: @retroactive Identifiable {}
