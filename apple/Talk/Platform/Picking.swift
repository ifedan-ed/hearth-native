// What the attach sheet and the camera hand the chat: a file on the device
// with its type, name and (for pictures) size, and where the recent
// photos come from (the photo library, or the samples in a test build).

import AVFoundation
import ImageIO
import Photos
import PhotosUI
import SwiftUI
import TalkKit
import UniformTypeIdentifiers

/// A file ready to send: copied into the app's temporary folder.
struct PickedFile {
    let path: String
    let mime: String
    let name: String
    let width: UInt32
    let height: UInt32

    /// A file from the Files picker (Hearth's provider or any other):
    /// copied while its security scope is open.
    static func copy(_ url: URL) -> PickedFile? {
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        let dest = FileManager.default.temporaryDirectory.appending(path: "send-\(UUID().uuidString)-\(url.lastPathComponent)")
        do {
            try FileManager.default.copyItem(at: url, to: dest)
        } catch {
            return nil
        }
        return make(dest, name: url.lastPathComponent)
    }

    /// A photo or video from the photo library's picker.
    static func from(_ item: PhotosPickerItem) async -> PickedFile? {
        guard let data = try? await item.loadTransferable(type: Data.self) else { return nil }
        let type = item.supportedContentTypes.first ?? .jpeg
        let name = "Photo." + (type.preferredFilenameExtension ?? "jpg")
        return write(data, name: name)
    }

    /// Bytes (a camera's picture, an exported photo) written to a file.
    static func write(_ data: Data, name: String) -> PickedFile? {
        let dest = FileManager.default.temporaryDirectory.appending(path: "send-\(UUID().uuidString)-\(name)")
        guard (try? data.write(to: dest)) != nil else { return nil }
        return make(dest, name: name)
    }

    /// The type from the name's extension; a picture's size read from its
    /// header (the core sends it with the photo).
    private static func make(_ url: URL, name: String) -> PickedFile {
        let m = measure(url)
        return PickedFile(path: url.path, mime: m.mime, name: name, width: m.width, height: m.height)
    }

    /// The same of a file shared from another app, which stays where it is.
    static func measure(_ url: URL) -> SharesModel.Measure {
        let type = UTType(filenameExtension: url.pathExtension) ?? .data
        var w: UInt32 = 0, h: UInt32 = 0
        if type.conforms(to: .image), let src = CGImageSourceCreateWithURL(url as CFURL, nil),
           let props = CGImageSourceCopyPropertiesAtIndex(src, 0, nil) as? [CFString: Any] {
            w = (props[kCGImagePropertyPixelWidth] as? UInt32) ?? 0
            h = (props[kCGImagePropertyPixelHeight] as? UInt32) ?? 0
        }
        return SharesModel.Measure(mime: type.preferredMIMEType ?? "application/octet-stream", width: w, height: h)
    }
}

/// Where the attach sheet's recent photos come from.
protocol PhotoSource: Sendable {
    /// The newest photos' ids (none when the library is not allowed).
    func recent(limit: Int) async -> [String]
    func thumbnail(_ id: String, side: CGFloat) async -> Image?
    /// The full photo, as a file to send.
    func export(_ id: String) async -> PickedFile?
}

/// The photo library (PhotoKit): asks once for access to read it.
struct LibraryPhotos: PhotoSource {
    func recent(limit: Int) async -> [String] {
        let status = await PHPhotoLibrary.requestAuthorization(for: .readWrite)
        guard status == .authorized || status == .limited else { return [] }
        let options = PHFetchOptions()
        options.sortDescriptors = [NSSortDescriptor(key: "creationDate", ascending: false)]
        options.fetchLimit = limit
        let result = PHAsset.fetchAssets(with: .image, options: options)
        return (0..<result.count).map { result.object(at: $0).localIdentifier }
    }

    func thumbnail(_ id: String, side: CGFloat) async -> Image? {
        guard let asset = PHAsset.fetchAssets(withLocalIdentifiers: [id], options: nil).firstObject else { return nil }
        let options = PHImageRequestOptions()
        options.deliveryMode = .opportunistic
        options.isNetworkAccessAllowed = true
        return await withCheckedContinuation { done in
            var resumed = false
            PHImageManager.default().requestImage(for: asset, targetSize: CGSize(width: side, height: side), contentMode: .aspectFill,
                                                  options: options) { image, info in
                // Opportunistic delivery may answer twice; the last is the sharp one.
                let degraded = (info?[PHImageResultIsDegradedKey] as? Bool) ?? false
                guard !resumed, !degraded || image == nil else { return }
                resumed = true
                done.resume(returning: image.map { Image(uiImage: $0) })
            }
        }
    }

    func export(_ id: String) async -> PickedFile? {
        guard let asset = PHAsset.fetchAssets(withLocalIdentifiers: [id], options: nil).firstObject else { return nil }
        let options = PHImageRequestOptions()
        options.isNetworkAccessAllowed = true
        options.version = .current
        let data: Data? = await withCheckedContinuation { done in
            PHImageManager.default().requestImageDataAndOrientation(for: asset, options: options) { data, _, _, _ in done.resume(returning: data) }
        }
        guard let data else { return nil }
        let name = PHAssetResource.assetResources(for: asset).first?.originalFilename ?? "Photo.jpg"
        return PickedFile.write(data, name: name)
    }
}

/// The camera (the system's own picker): a photo taken becomes a file.
struct CameraPicker: UIViewControllerRepresentable {
    let taken: (PickedFile) -> Void
    @Environment(\.dismiss) private var dismiss

    func makeUIViewController(context: Context) -> UIImagePickerController {
        let picker = UIImagePickerController()
        picker.sourceType = UIImagePickerController.isSourceTypeAvailable(.camera) ? .camera : .photoLibrary
        picker.delegate = context.coordinator
        return picker
    }

    func updateUIViewController(_ controller: UIImagePickerController, context: Context) {}

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    final class Coordinator: NSObject, UIImagePickerControllerDelegate, UINavigationControllerDelegate {
        let parent: CameraPicker
        init(_ parent: CameraPicker) { self.parent = parent }

        func imagePickerController(_ picker: UIImagePickerController, didFinishPickingMediaWithInfo info: [UIImagePickerController.InfoKey: Any]) {
            if let image = info[.originalImage] as? UIImage, let data = image.jpegData(compressionQuality: 0.85),
               let file = PickedFile.write(data, name: "Photo.jpg") {
                parent.taken(file)
            }
            parent.dismiss()
        }

        func imagePickerControllerDidCancel(_ picker: UIImagePickerController) {
            parent.dismiss()
        }
    }
}

extension EnvironmentValues {
    /// The attach sheet's recent photos (the library; the samples in a
    /// test build with HEARTH_TEST_TALK=samples).
    @Entry var photoSource: any PhotoSource = LibraryPhotos()
}
