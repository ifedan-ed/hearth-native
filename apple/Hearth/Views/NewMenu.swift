// Files' New menu: a folder, and uploads from Photos, the camera (iPhone
// and iPad) or files. Every upload is copied into the core's staging
// folder and handed over (owned), so it goes on in the background.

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
    @State private var photosShown = false
    @State private var photos: [PhotosPickerItem] = []
    @State private var importerShown = false
    @State private var cameraShown = false

    var body: some View {
        Menu {
            Button("New folder", systemImage: "folder.badge.plus") {
                presenter.newName = ""
                presenter.newFolderIn = dir
            }
            .accessibilityIdentifier("new.folder")
            Button("Photos", systemImage: "photo.on.rectangle") { photosShown = true }
                .accessibilityIdentifier("new.photos")
            #if os(iOS)
            if UIImagePickerController.isSourceTypeAvailable(.camera) {
                Button("Camera", systemImage: "camera") { cameraShown = true }
                    .accessibilityIdentifier("new.camera")
            }
            #endif
            Button("Files", systemImage: "doc.badge.plus") { importerShown = true }
                .accessibilityIdentifier("new.files")
            #if HEARTH_TEST_SEAMS
            // The UI tests' stand-in for a picker (which a test cannot
            // drive): a small file made here, uploaded as a picked one is.
            if ProcessInfo.processInfo.environment["HEARTH_TEST_UPLOAD"] == "1" {
                Button("Test file") { uploadTestFile() }
                    .accessibilityIdentifier("new.testfile")
            }
            #endif
        } label: {
            Label("New", systemImage: "plus")
        }
        .disabled(!mayCreate)
        .accessibilityIdentifier("new.menu")
        .photosPicker(isPresented: $photosShown, selection: $photos, maxSelectionCount: 50, matching: .any(of: [.images, .videos]))
        .onChange(of: photos) {
            let picked = photos
            photos = []
            Task { await upload(picked) }
        }
        .fileImporter(isPresented: $importerShown, allowedContentTypes: [.item], allowsMultipleSelection: true) { result in
            guard case .success(let urls) = result else { return }
            for url in urls {
                let scoped = url.startAccessingSecurityScopedResource()
                files.upload(copyOf: url, into: dir)
                if scoped { url.stopAccessingSecurityScopedResource() }
            }
        }
        #if os(iOS)
        .fullScreenCover(isPresented: $cameraShown) {
            CameraPicker { file in
                files.upload(copyOf: file, into: dir)
                try? FileManager.default.removeItem(at: file.deletingLastPathComponent())
            }
            .ignoresSafeArea()
        }
        #endif
    }

    /// Each picked photo or video, as its original file.
    private func upload(_ items: [PhotosPickerItem]) async {
        for item in items {
            guard let picked = try? await item.loadTransferable(type: PickedFile.self) else { continue }
            files.upload(copyOf: picked.url, into: dir)
            try? FileManager.default.removeItem(at: picked.url.deletingLastPathComponent())
        }
    }

    #if HEARTH_TEST_SEAMS
    private func uploadTestFile() {
        guard let file = try? files.stagingFile(named: "Test upload.txt") else { return }
        try? Data("A file from the UI tests.\n".utf8).write(to: file)
        files.upload(staged: file, into: dir)
    }
    #endif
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
