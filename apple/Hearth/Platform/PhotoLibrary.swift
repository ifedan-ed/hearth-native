// Photos and videos from the photo library, uploaded as the originals
// under their own names (IMG_0412.MOV). SwiftUI's photos picker hands an
// item over as a temporary file with a made-up name, and a video
// converted to MP4 unless asked otherwise; the system picker
// (PHPickerViewController) gives the item provider, which has the
// library's name, and the current representation, which is the original's
// bytes (no conversion: the person's file, and no wait for one).

import HearthKit
import os
import PhotosUI
import ShareKit
import SwiftUI
import UniformTypeIdentifiers

/// The system's photo library picker: photos and videos, up to 50 at a
/// time, handed back as the picker's results.
@MainActor
struct PhotoLibraryPicker {
    let picked: ([PHPickerResult]) -> Void

    fileprivate func controller(_ coordinator: Coordinator) -> PHPickerViewController {
        var c = PHPickerConfiguration()
        c.selectionLimit = 50
        c.filter = .any(of: [.images, .videos])
        c.preferredAssetRepresentationMode = .current
        let p = PHPickerViewController(configuration: c)
        p.delegate = coordinator
        return p
    }

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    // PhotosUI calls its delegate on the main thread, where the
    // coordinator lives.
    @MainActor
    final class Coordinator: NSObject, @preconcurrency PHPickerViewControllerDelegate {
        let parent: PhotoLibraryPicker
        init(_ parent: PhotoLibraryPicker) { self.parent = parent }

        func picker(_ picker: PHPickerViewController, didFinishPicking results: [PHPickerResult]) {
            parent.picked(results)
        }
    }
}

#if os(iOS)
extension PhotoLibraryPicker: UIViewControllerRepresentable {
    func makeUIViewController(context: Context) -> PHPickerViewController { controller(context.coordinator) }
    func updateUIViewController(_ controller: PHPickerViewController, context: Context) {}
}
#else
extension PhotoLibraryPicker: NSViewControllerRepresentable {
    func makeNSViewController(context: Context) -> PHPickerViewController { controller(context.coordinator) }
    func updateNSViewController(_ controller: PHPickerViewController, context: Context) {}
}
#endif

/// Picked library items into uploads.
@MainActor
enum LibraryUploads {
    private nonisolated static let log = Logger(subsystem: "com.danvics.hearth", category: "uploads")

    /// Each item's original file, moved into the core's staging folder
    /// under the library's name and handed to an upload into `dir`.
    static func upload(_ results: [PHPickerResult], into dir: String, files: FilesModel) {
        for result in results {
            let provider = result.itemProvider
            guard let type = mediaType(of: provider) else { continue }
            let extensions = ([type.preferredFilenameExtension].compactMap { $0 } + (type.tags[.filenameExtension] ?? []))
            let suggested = provider.suggestedName
            let folder: URL
            do {
                folder = try files.stagingFolder()
            } catch {
                files.notice = CoreErrors.message(error)
                continue
            }
            provider.loadFileRepresentation(forTypeIdentifier: type.identifier) { url, error in
                // The file is the system's until this returns: moved now
                // (a rename on the same volume, however large the video).
                guard let url else {
                    let message = error?.localizedDescription ?? "The item could not be read"
                    log.error("library item: \(message, privacy: .public)")
                    Task { @MainActor in files.notice = message }
                    return
                }
                // The library's name; else, for a temporary copy the
                // system named by a UUID, "Video 2026-12-11 14.10.05.mov".
                let kind: SharedKind = type.conforms(to: .movie) ? .movie : .picture
                let name = ShareNames.name(suggested: suggested, extensions: extensions, fileName: url.lastPathComponent,
                                           kind: kind, at: Date())
                let staged = folder.appendingPathComponent(FilesModel.stagedName(name))
                do {
                    try FileManager.default.moveItem(at: url, to: staged)
                } catch {
                    let message = error.localizedDescription
                    Task { @MainActor in files.notice = message }
                    return
                }
                Task { @MainActor in files.upload(staged: staged, into: dir, name: staged.lastPathComponent) }
            }
        }
    }

    /// The item's own type: the first it offers that is a picture or a
    /// film (a Live Photo's bundle is neither: its still picture is sent).
    private static func mediaType(of provider: NSItemProvider) -> UTType? {
        provider.registeredTypeIdentifiers.lazy.compactMap { UTType($0) }.first {
            $0.conforms(to: .movie) || $0.conforms(to: .image)
        }
    }
}
