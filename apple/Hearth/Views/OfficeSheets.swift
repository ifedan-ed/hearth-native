// The sheets around Hearth's editors: New's office document (a name,
// Blank or a shared template, Create), New Typst document (where it
// starts, a name, Create) and an office document another app handed over
// (its folder, Open). Each ends by opening the file in its editor, in the
// page kept for opens when there is one (openMade).

import HearthCore
import HearthKit
import SwiftUI

/// New document, spreadsheet or presentation (NewDocumentModel).
struct NewDocumentSheet: View {
    @Bindable var model: NewDocumentModel
    let done: () -> Void
    @Environment(AppModel.self) private var app
    @FocusState private var nameFocused: Bool
    /// The name field's selection: the whole suggested name once the field
    /// has focus, so what the person types replaces it (as Android's
    /// dialog does) instead of running on after "Document".
    @State private var nameSelection: TextSelection?

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    TextField("Name", text: $model.name, selection: $nameSelection)
                        .focused($nameFocused)
                        .onChange(of: nameFocused) { _, focused in
                            if focused { nameSelection = TextSelection(range: model.name.startIndex..<model.name.endIndex) }
                        }
                        .submitLabel(.done)
                        .onSubmit(create)
                        .accessibilityIdentifier("office.new.name")
                } footer: {
                    Text(model.fileName).accessibilityIdentifier("office.new.file")
                }
                if !model.templates.isEmpty {
                    Picker("Template", selection: $model.template) {
                        Text("Blank").tag(Int64?.none)
                        ForEach(model.templates, id: \.id) { Text($0.name).tag(Int64?.some($0.id)) }
                    }
                    .accessibilityIdentifier("office.new.template")
                }
                if let error = model.error {
                    Text(error).foregroundStyle(.red).accessibilityIdentifier("office.new.error")
                }
            }
            .navigationTitle(model.kind.title)
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel", action: done) }
                ToolbarItem(placement: .confirmationAction) {
                    if model.busy {
                        ProgressView()
                    } else {
                        Button("Create", action: create)
                            .disabled(!model.mayCreate)
                            .accessibilityIdentifier("office.new.create")
                    }
                }
            }
            .task { await model.loadTemplates() }
            .onAppear { nameFocused = true }
        }
        #if os(macOS)
        .frame(minWidth: 380, minHeight: 220)
        #endif
    }

    /// Makes the document and opens it in the editor.
    private func create() {
        Task {
            guard let entry = await model.create() else { return }
            done()
            await openMade(entry, app: app)
        }
    }
}

/// New Typst document (NewTypstModel).
struct NewTypstSheet: View {
    @Bindable var model: NewTypstModel
    let done: () -> Void
    @Environment(AppModel.self) private var app
    @FocusState private var nameFocused: Bool
    /// As New document's: the whole name selected once the field has
    /// focus, and again when a template choice renames it, so typing
    /// replaces it.
    @State private var nameSelection: TextSelection?

    /// Selects all of the name.
    private func selectName() {
        nameSelection = TextSelection(range: model.name.startIndex..<model.name.endIndex)
    }

    var body: some View {
        NavigationStack {
            Form {
                Picker("Template", selection: Binding(get: { model.template }, set: { model.choose($0); if nameFocused { selectName() } })) {
                    ForEach(TypstTemplate.all, id: \.self) { Text($0.label).tag($0) }
                }
                .pickerStyle(.segmented)
                .accessibilityIdentifier("typst.new.template")
                Section {
                    TextField("Name", text: $model.name, selection: $nameSelection)
                        .focused($nameFocused)
                        .onChange(of: nameFocused) { _, focused in if focused { selectName() } }
                        .submitLabel(.done)
                        .onSubmit(create)
                        .accessibilityIdentifier("typst.new.name")
                } footer: {
                    Text(model.fileName).accessibilityIdentifier("typst.new.file")
                }
                if let error = model.error {
                    Text(error).foregroundStyle(.red).accessibilityIdentifier("typst.new.error")
                }
            }
            .navigationTitle("New Typst document")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel", action: done) }
                ToolbarItem(placement: .confirmationAction) {
                    if model.busy {
                        ProgressView()
                    } else {
                        Button("Create", action: create)
                            .disabled(!model.mayCreate)
                            .accessibilityIdentifier("typst.new.create")
                    }
                }
            }
        }
        #if os(macOS)
        .frame(minWidth: 380, minHeight: 240)
        #endif
    }

    /// Makes the document and opens it in the Typst editor.
    private func create() {
        Task {
            guard let entry = await model.create() else { return }
            done()
            await openMade(entry, app: app)
        }
    }
}

/// A document another app handed over: its name, the folder it goes into
/// (the last one used is offered; My files and the top folders to pick
/// from), Open.
struct OfficeImportSheet: View {
    @Bindable var model: OfficeImport
    let files: FilesModel
    let done: () -> Void
    @Environment(AppModel.self) private var app

    var body: some View {
        NavigationStack {
            Form {
                Label { Text(model.name) } icon: { Image("ic_file") }
                    .accessibilityIdentifier("office.import.name")
                Picker("Folder", selection: $model.folder) {
                    Text("My files").tag("/")
                    ForEach(files.places, id: \.path) { Text($0.name).tag($0.path) }
                    if model.folder != "/" && !files.places.contains(where: { $0.path == model.folder }) {
                        // The whole path, wrapped as it needs: it is what the
                        // person checks before Open.
                        Text(model.folderShown).tag(model.folder)
                    }
                }
                .accessibilityIdentifier("office.import.folder")
                if let error = model.error {
                    Text(error).foregroundStyle(.red).accessibilityIdentifier("office.import.error")
                }
            }
            .navigationTitle("Open in Hearth")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel", action: done) }
                ToolbarItem(placement: .confirmationAction) {
                    if model.busy {
                        ProgressView()
                    } else {
                        Button("Open", action: open).accessibilityIdentifier("office.import.open")
                    }
                }
            }
            .task { await files.folder("/").refresh() }
        }
        #if os(macOS)
        .frame(minWidth: 380, minHeight: 220)
        #endif
    }

    /// Brings the file in, then opens it in the editor.
    private func open() {
        Task {
            guard let entry = await model.bring() else { return }
            done()
            await openMade(entry, app: app)
        }
    }
}

/// Opens a file made or brought in by these sheets in its editor: the
/// kept page when there is one, else a page of its own. A sheet closing
/// and a cover opening in the same moment leave the cover unshown, so it
/// opens a moment after.
@MainActor
func openMade(_ entry: FileEntry, app: AppModel) async {
    guard let path = entry.madePath else { return }
    try? await Task.sleep(for: .milliseconds(450))
    if let kept = KeptOffice.current, await kept.open(path, title: entry.name) { return }
    await app.openWeb(path, title: entry.name)
}

/// A file another app hands over, made readable for later: the sheet asks
/// for its folder first, and a file outside the app (security-scoped, as
/// the Files app gives one) may be read only while it is being handed
/// over. Such a file is copied into the app's own Inbox (tmp/Inbox) at
/// once; one the app can already read (the system's copy in
/// Documents/Inbox) and any other link are passed on as they are.
enum HandedOver {
    static func readable(_ url: URL) -> URL {
        guard url.isFileURL, url.startAccessingSecurityScopedResource() else { return url }
        defer { url.stopAccessingSecurityScopedResource() }
        let inbox = FileManager.default.temporaryDirectory.appendingPathComponent("Inbox", isDirectory: true)
        let copy = inbox.appendingPathComponent(url.lastPathComponent)
        do {
            try FileManager.default.createDirectory(at: inbox, withIntermediateDirectories: true)
            try? FileManager.default.removeItem(at: copy)
            try FileManager.default.copyItem(at: url, to: copy)
            return copy
        } catch {
            // Not copied: the original is offered, and bringing it in says
            // what failed.
            return url
        }
    }
}
