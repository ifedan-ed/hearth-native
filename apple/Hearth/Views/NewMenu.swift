// Files' New menu and Home's round actions: a folder, and uploads from
// Photos, the camera (iPhone and iPad) or files. Every upload is copied
// into the core's staging folder and handed over (owned), so it goes on
// in the background.

import HearthCore
import HearthKit
import PhotosUI
import SwiftUI
import UniformTypeIdentifiers
#if os(iOS)
import UIKit
#endif

struct NewMenu: View {
    let dir: String
    let files: FilesModel
    /// Handed in: toolbar items are outside the stack's environment on the Mac.
    let presenter: Presenter
    let mayCreate: Bool

    var body: some View {
        Menu {
            NewChoices(dir: dir, files: files, presenter: presenter)
        } label: {
            Label { Text("New") } icon: { Image("ic_add") }
        }
        .disabled(!mayCreate)
        .accessibilityIdentifier("new.menu")
    }
}

/// The things one can make or add into `dir`: a note and a quick capture
/// (in Notes, when the account has it), a text file (opened in the app's
/// editor), a document, spreadsheet or presentation (in Office, when the
/// account has it), a Typst document, a scan, a folder, photos, a photo
/// taken now (iPhone and iPad), files. Each choice only says what it is
/// for; the pickers belong to the Presenter's presentations
/// (NewPresentations), so Home's round actions start the same ones.
struct NewChoices: View {
    let dir: String
    let files: FilesModel
    let presenter: Presenter

    var body: some View {
        #if HEARTH_TEST_SEAMS
        // The UI tests' stand-in for a picker (which a test cannot
        // drive): a small file made here, uploaded as a picked one is.
        // First, so it is in view at the largest text size too (at the
        // end of the menu, below its fold, a test's swipe to reach it
        // picked another item).
        if ProcessInfo.processInfo.environment["HEARTH_TEST_UPLOAD"] == "1" {
            Button("Test file") { uploadTestFile() }
                .accessibilityIdentifier("new.testfile")
        }
        #endif
        if let newNote = presenter.newNote {
            Button(action: newNote) { Label { Text("New note") } icon: { Image("ic_app_notes") } }
                .accessibilityIdentifier("new.note")
        }
        if presenter.notes != nil {
            Button { presenter.capturing = true } label: { Label { Text("Quick capture") } icon: { Image("ic_note_quick") } }
                .accessibilityIdentifier("new.capture")
        }
        Button {
            Task { if let made = await files.newTextFile(in: dir) { presenter.editingText = TextFileModel(entry: made, files: files) } }
        } label: {
            Label { Text("New text file") } icon: { Image("ic_file_document") }
        }
        .accessibilityIdentifier("new.text")
        if let format = presenter.officeFormat {
            ForEach(OfficeKind.all, id: \.self) { kind in
                Button { presenter.newDocument = files.newDocument(kind, in: dir, format: format) } label: {
                    Label { Text(kind.title) } icon: { Image(kind.icon) }
                }
                .accessibilityIdentifier("new.office.\(kind)")
            }
        }
        Button { presenter.newTypst = files.newTypst(in: dir) } label: {
            Label { Text("New Typst document") } icon: { Image("ic_code") }
        }
        .accessibilityIdentifier("new.typst")
        #if os(iOS)
        if DocumentCamera.supported {
            Button { presenter.scanInto = dir } label: { Label { Text("Scan") } icon: { Image("ic_scan") } }
                .accessibilityIdentifier("new.scan")
        }
        #endif
        Button { presenter.newName = ""; presenter.newFolderIn = dir } label: {
            Label { Text("New folder") } icon: { Image("ic_folder_plus") }
        }
        .accessibilityIdentifier("new.folder")
        Button { presenter.photosInto = dir } label: { Label { Text("Upload photos") } icon: { Image("ic_image_add") } }
            .accessibilityIdentifier("new.photos")
        #if os(iOS)
        if CameraPicker.supported {
            Button { presenter.cameraInto = dir } label: { Label { Text("Take photo") } icon: { Image("ic_camera") } }
                .accessibilityIdentifier("new.camera")
        }
        #endif
        Button { presenter.filesInto = dir } label: { Label { Text("Upload files") } icon: { Image("ic_upload") } }
            .accessibilityIdentifier("new.files")
    }

    #if HEARTH_TEST_SEAMS
    private func uploadTestFile() {
        guard let file = try? files.stagingFile(named: "Test upload.txt") else { return }
        try? Data("A file from the UI tests.\n".utf8).write(to: file)
        files.upload(staged: file, into: dir)
    }
    #endif
}

/// The pickers the Presenter asks for (photos, files, the camera), each
/// uploading into the folder it was asked for. Every upload is copied into
/// the core's staging folder and handed over, so it goes on in the
/// background.
struct NewPresentations: ViewModifier {
    let files: FilesModel
    @Bindable var presenter: Presenter
    /// Where the files picked go: kept apart from the ask, which the
    /// picker's binding clears before its result arrives.
    @State private var filesDir = "/"

    func body(content: Content) -> some View {
        content
            .sheet(isPresented: shown(\.photosInto)) {
                let dir = presenter.photosInto ?? "/"
                PhotoLibraryPicker { results in
                    presenter.photosInto = nil
                    LibraryUploads.upload(results, into: dir, files: files)
                }
                .ignoresSafeArea()
            }
            .onChange(of: presenter.filesInto) { if let d = presenter.filesInto { filesDir = d } }
            .fileImporter(isPresented: shown(\.filesInto), allowedContentTypes: [.item], allowsMultipleSelection: true) { result in
                let dir = filesDir
                guard case .success(let urls) = result else { return }
                for url in urls {
                    let scoped = url.startAccessingSecurityScopedResource()
                    files.upload(copyOf: url, into: dir)
                    if scoped { url.stopAccessingSecurityScopedResource() }
                }
            }
            .sheet(isPresented: $presenter.capturing) {
                if let notes = presenter.notes {
                    CaptureView(full: true, save: { draft in
                        notes.capture(draft)
                        presenter.capturing = false
                    }, cancel: { presenter.capturing = false })
                }
            }
            .sheet(item: $presenter.scanned) { scan in
                ScanSaveView(scan: scan, files: files) { presenter.scanned = nil }
            }
            #if os(iOS)
            .fullScreenCover(isPresented: shown(\.scanInto)) {
                let dir = presenter.scanInto ?? "/"
                DocumentCamera { pages in
                    // The save sheet comes once the camera's cover has gone
                    // (one presentation at a time on a view).
                    Task { @MainActor in
                        try? await Task.sleep(for: .milliseconds(500))
                        presenter.scanned = ScannedPages(pages: pages, into: dir)
                    }
                }
                .ignoresSafeArea()
            }
            .fullScreenCover(isPresented: shown(\.cameraInto)) {
                let dir = presenter.cameraInto ?? "/"
                CameraPicker { file in
                    guard let file else { return files.unread() }
                    files.upload(copyOf: file, into: dir)
                    try? FileManager.default.removeItem(at: file.deletingLastPathComponent())
                }
                .ignoresSafeArea()
            }
            #endif
    }

    /// A picker's shown state: whether the presenter names a folder for it.
    private func shown(_ key: ReferenceWritableKeyPath<Presenter, String?>) -> Binding<Bool> {
        Binding(get: { presenter[keyPath: key] != nil }, set: { if !$0 { presenter[keyPath: key] = nil } })
    }
}
