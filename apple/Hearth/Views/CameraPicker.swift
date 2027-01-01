// The system's camera as a picker (New's Take photo, a note's camera,
// Quick capture's, the Copilot's Take photo), its photo or video written
// to a file of its own.

import SwiftUI
import UniformTypeIdentifiers
#if os(iOS)
import UIKit
#endif

#if os(iOS)
/// The camera, for a photo or a video (handed on as a file); with
/// `photosOnly`, photos alone (Quick capture's).
/// Test builds may stand in a photo of their own (TestCamera), as the
/// simulator has no camera.
/// `taken` is told nil when what was taken could not be written.
struct CameraPicker: UIViewControllerRepresentable {
    var photosOnly = false
    let taken: (URL?) -> Void
    @Environment(\.dismiss) private var dismiss

    /// Whether this device has a camera to take a photo with.
    static var supported: Bool { UIImagePickerController.isSourceTypeAvailable(.camera) || TestCamera.on }

    func makeUIViewController(context: Context) -> UIViewController {
        #if HEARTH_TEST_SEAMS
        if TestCamera.on {
            // Handed on once the cover is up, as the camera's photo is.
            Task { @MainActor in
                dismiss()
                taken(TestCamera.photo())
            }
            return UIViewController()
        }
        #endif
        let p = UIImagePickerController()
        p.sourceType = .camera
        p.mediaTypes = photosOnly ? [UTType.image.identifier] : [UTType.image.identifier, UTType.movie.identifier]
        p.delegate = context.coordinator
        return p
    }

    func updateUIViewController(_ controller: UIViewController, context: Context) {}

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
            var kept: URL?
            if let movie = info[.mediaURL] as? URL {
                let file = dir.appendingPathComponent("Video \(stamp).\(movie.pathExtension)")
                if (try? FileManager.default.copyItem(at: movie, to: file)) != nil { kept = file }
            } else if let image = info[.originalImage] as? UIImage, let data = image.jpegData(compressionQuality: 0.9) {
                let file = dir.appendingPathComponent("Photo \(stamp).jpg")
                if (try? data.write(to: file)) != nil { kept = file }
            }
            parent.taken(kept)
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

/// The UI tests' stand-in for the camera (which the simulator does not
/// have): a photo drawn here and written as the camera's is, under the
/// camera's name; HEARTH_TEST_CAMERA=unwritten, one that could not be.
enum TestCamera {
    static var on: Bool {
        #if HEARTH_TEST_SEAMS
        ProcessInfo.processInfo.environment["HEARTH_TEST_CAMERA"] != nil
        #else
        false
        #endif
    }

    #if HEARTH_TEST_SEAMS && os(iOS)
    @MainActor static func photo() -> URL? {
        if ProcessInfo.processInfo.environment["HEARTH_TEST_CAMERA"] == "unwritten" { return nil }
        let size = CGSize(width: 800, height: 600)
        let image = UIGraphicsImageRenderer(size: size).image { ctx in
            UIColor(red: 0.55, green: 0.75, blue: 0.9, alpha: 1).setFill()
            ctx.fill(CGRect(origin: .zero, size: size))
            UIColor(red: 0.3, green: 0.6, blue: 0.35, alpha: 1).setFill()
            ctx.fill(CGRect(x: 0, y: 380, width: 800, height: 220))
            UIColor(red: 0.98, green: 0.85, blue: 0.3, alpha: 1).setFill()
            ctx.cgContext.fillEllipse(in: CGRect(x: 560, y: 70, width: 140, height: 140))
        }
        guard let data = image.jpegData(compressionQuality: 0.9) else { return nil }
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let file = dir.appendingPathComponent("Photo \(CameraPicker.Coordinator.stamp.string(from: Date())).jpg")
        return (try? data.write(to: file)) == nil ? nil : file
    }
    #endif
}
