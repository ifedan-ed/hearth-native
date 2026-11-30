// Scanning documents (iPhone and iPad): VisionKit's document camera (edges
// found, cropped, straightened, filters, several pages), then the save
// sheet: the name ("Scan YYYY-MM-DD HH.MM", selected), PDF or pictures,
// and the folder (the last one scans went to, else where New was opened).
// The pages are staged and queued like any upload, so a scan made offline
// goes up when the network is back; Hearth's text recognition makes it
// searchable once it arrives.

import HearthCore
import HearthKit
import SwiftUI
#if os(iOS)
import UIKit
import VisionKit
#endif

/// A finished scan's pages (JPEG), waiting for its name and folder.
struct ScannedPages: Identifiable {
    let id = UUID()
    let pages: [Data]
    /// Where New was opened (the folder scans go to when none was used yet).
    let into: String
}

#if os(iOS)
/// VisionKit's document camera, its pages handed to `scanned`.
struct DocumentCamera: UIViewControllerRepresentable {
    let scanned: ([Data]) -> Void
    @Environment(\.dismiss) private var dismiss

    /// Whether this device can scan (a camera VisionKit supports).
    static var supported: Bool { VNDocumentCameraViewController.isSupported }

    func makeUIViewController(context: Context) -> VNDocumentCameraViewController {
        let c = VNDocumentCameraViewController()
        c.delegate = context.coordinator
        return c
    }

    func updateUIViewController(_ controller: VNDocumentCameraViewController, context: Context) {}

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    // VisionKit calls its delegate on the main thread, where the
    // coordinator lives; it does not say so in its declarations yet.
    @MainActor
    final class Coordinator: NSObject, @preconcurrency VNDocumentCameraViewControllerDelegate {
        let parent: DocumentCamera
        init(_ parent: DocumentCamera) { self.parent = parent }

        func documentCameraViewController(_ controller: VNDocumentCameraViewController, didFinishWith scan: VNDocumentCameraScan) {
            let pages = (0..<scan.pageCount).compactMap { scan.imageOfPage(at: $0).jpegData(compressionQuality: 0.85) }
            parent.dismiss()
            if !pages.isEmpty { parent.scanned(pages) }
        }

        func documentCameraViewControllerDidCancel(_ controller: VNDocumentCameraViewController) {
            parent.dismiss()
        }

        func documentCameraViewController(_ controller: VNDocumentCameraViewController, didFailWithError error: Error) {
            parent.dismiss()
        }
    }
}
#endif

/// The save sheet of a scan.
struct ScanSaveView: View {
    let scan: ScannedPages
    let files: FilesModel
    let done: () -> Void
    @AppStorage("scan.lastFolder") private var lastFolder = ""
    @State private var name = ScanNames.defaultName()
    @State private var pdf = true
    @State private var folder = "/"
    @State private var problem: String?

    var body: some View {
        NavigationStack {
            Form {
                TextField("Name", text: $name)
                    .accessibilityIdentifier("scan.name")
                Picker("Save as", selection: $pdf) {
                    Text("PDF").tag(true)
                    Text("Pictures").tag(false)
                }
                .pickerStyle(.segmented)
                .accessibilityIdentifier("scan.format")
                Picker("Folder", selection: $folder) {
                    Text("My files").tag("/")
                    ForEach(files.places, id: \.path) { Text($0.name).tag($0.path) }
                    if folder != "/" && !files.places.contains(where: { $0.path == folder }) {
                        Text((folder as NSString).lastPathComponent).tag(folder)
                    }
                }
                .accessibilityIdentifier("scan.folder")
                if let problem { Text(problem).foregroundStyle(.red) }
            }
            .navigationTitle("Save scan")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel", action: done) }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save") { save() }.accessibilityIdentifier("scan.save")
                }
            }
            .onAppear { folder = lastFolder.isEmpty ? scan.into : lastFolder }
        }
    }

    /// Stages the PDF (or each page) and queues it into the folder.
    private func save() {
        do {
            let parts: [(String, Data)] = pdf
                ? [(ScanNames.fileName(name, pdf: true), try ScanPDF.make(pages: scan.pages))]
                : scan.pages.enumerated().map { i, d in
                    (ScanNames.fileName(name, pdf: false, page: scan.pages.count > 1 ? i + 1 : nil), d)
                }
            for (file, data) in parts {
                let staged = try files.stagingFile(named: file)
                try data.write(to: staged)
                files.upload(staged: staged, into: folder)
            }
            lastFolder = folder
            done()
        } catch {
            problem = CoreErrors.message(error)
        }
    }
}
