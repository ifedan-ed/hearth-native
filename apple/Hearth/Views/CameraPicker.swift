// The system's camera as a picker (New's Take photo, a note's camera,
// Quick capture's), its photo or video written to a file of its own.

import SwiftUI
import UniformTypeIdentifiers
#if os(iOS)
import UIKit
#endif

#if os(iOS)
/// The camera, for a photo or a video (handed on as a file); with
/// `photosOnly`, photos alone (Quick capture's).
struct CameraPicker: UIViewControllerRepresentable {
    var photosOnly = false
    let taken: (URL) -> Void
    @Environment(\.dismiss) private var dismiss

    func makeUIViewController(context: Context) -> UIImagePickerController {
        let p = UIImagePickerController()
        p.sourceType = .camera
        p.mediaTypes = photosOnly ? [UTType.image.identifier] : [UTType.image.identifier, UTType.movie.identifier]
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
