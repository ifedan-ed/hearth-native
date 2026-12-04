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

/// The things one can make or add into `dir`: a note (in Notes, when the
/// account has it), a document, spreadsheet or presentation (in Office,
/// when the account has it), a Typst document, a scan, a folder, photos, a photo taken now (iPhone
/// and iPad), files. Each choice only says what it is
/// for; the pickers belong to the Presenter's presentations
/// (NewPresentations), so Home's round actions start the same ones.
struct NewChoices: View {
    let dir: String
    let files: FilesModel
    let presenter: Presenter

    var body: some View {
        if let newNote = presenter.newNote {
            Button(action: newNote) { Label { Text("New note") } icon: { Image("ic_app_notes") } }
                .accessibilityIdentifier("new.note")
        }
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
        if UIImagePickerController.isSourceTypeAvailable(.camera) {
            Button { presenter.cameraInto = dir } label: { Label { Text("Take photo") } icon: { Image("ic_camera") } }
                .accessibilityIdentifier("new.camera")
        }
        #endif
        Button { presenter.filesInto = dir } label: { Label { Text("Upload files") } icon: { Image("ic_upload") } }
            .accessibilityIdentifier("new.files")
        #if HEARTH_TEST_SEAMS
        // The UI tests' stand-in for a picker (which a test cannot
        // drive): a small file made here, uploaded as a picked one is.
        if ProcessInfo.processInfo.environment["HEARTH_TEST_UPLOAD"] == "1" {
            Button("Test file") { uploadTestFile() }
                .accessibilityIdentifier("new.testfile")
        }
        #endif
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
    @State private var photos: [PhotosPickerItem] = []
    /// Where the photos and files picked go: kept apart from the ask,
    /// which the picker's binding clears before its result arrives.
    @State private var photosDir = "/"
    @State private var filesDir = "/"

    func body(content: Content) -> some View {
        content
            .photosPicker(isPresented: shown(\.photosInto), selection: $photos, maxSelectionCount: 50,
                          matching: .any(of: [.images, .videos]))
            .onChange(of: presenter.photosInto) { if let d = presenter.photosInto { photosDir = d } }
            .onChange(of: photos) {
                let picked = photos
                let dir = photosDir
                photos = []
                Task { await upload(picked, into: dir) }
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

    /// Each picked photo or video, as its original file.
    private func upload(_ items: [PhotosPickerItem], into dir: String) async {
        for item in items {
            guard let picked = try? await item.loadTransferable(type: PickedFile.self) else { continue }
            files.upload(copyOf: picked.url, into: dir)
            try? FileManager.default.removeItem(at: picked.url.deletingLastPathComponent())
        }
    }
}

/// A photo or video from Photos as its original file (copied out of the
/// picker's temporary place, which goes when the call returns).
struct PickedFile: Transferable {
    let url: URL

    static var transferRepresentation: some TransferRepresentation {
        FileRepresentation(importedContentType: .item) { received in
            let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
            try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            let copy = dir.appendingPathComponent(received.file.lastPathComponent)
            try FileManager.default.copyItem(at: received.file, to: copy)
            return PickedFile(url: copy)
        }
    }
}

#if os(iOS)
/// The camera, for a photo or a video (handed on as a file).
struct CameraPicker: UIViewControllerRepresentable {
    let taken: (URL) -> Void
    @Environment(\.dismiss) private var dismiss

    func makeUIViewController(context: Context) -> UIImagePickerController {
        let p = UIImagePickerController()
        p.sourceType = .camera
        p.mediaTypes = [UTType.image.identifier, UTType.movie.identifier]
        p.delegate = context.coordinator
        return p
    }

    func updateUIViewController(_ controller: UIImagePickerController, context: Context) {}

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    @MainActor
    final class Coordinator: NSObject, UIImagePickerControllerDelegate, UINavigationControllerDelegate {
        let parent: CameraPicker
        init(_ parent: CameraPicker) { self.parent = parent }

        func imagePickerController(_ picker: UIImagePickerController,
                                   didFinishPickingMediaWithInfo info: [UIImagePickerController.InfoKey: Any]) {
            let stamp = Self.stamp.string(from: Date())
            let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
            try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            if let movie = info[.mediaURL] as? URL {
                let file = dir.appendingPathComponent("Video \(stamp).\(movie.pathExtension)")
                if (try? FileManager.default.copyItem(at: movie, to: file)) != nil { parent.taken(file) }
            } else if let image = info[.originalImage] as? UIImage, let data = image.jpegData(compressionQuality: 0.9) {
                let file = dir.appendingPathComponent("Photo \(stamp).jpg")
                if (try? data.write(to: file)) != nil { parent.taken(file) }
            }
            parent.dismiss()
        }

        func imagePickerControllerDidCancel(_ picker: UIImagePickerController) {
            parent.dismiss()
        }

        static let stamp: DateFormatter = {
            let f = DateFormatter()
            f.dateFormat = "yyyy-MM-dd HH.mm.ss"
            return f
        }()
    }
}
#endif
