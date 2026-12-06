// Scanning documents (iPhone and iPad): VisionKit's document camera (edges
// found, cropped, straightened, filters, several pages), then Scan's one
// screen: the pages' grid above the save form, so scan, arrange, save as
// PDF reads top to bottom. In the grid a page is dragged to reorder,
// tapped to turn, crop or delete; Add pages scans more. The form: the
// name ("Scan YYYY-MM-DD HH.MM"), PDF (the default) or pictures, and the
// folder (the last one scans went to, else where New was opened). The PDF
// is the core's (pdf_from_scan, the same file as Android makes); it is
// staged and queued like any upload, so a scan made offline goes up when
// the network is back.

import HearthCore
import HearthKit
import ImageIO
import SwiftUI
import UniformTypeIdentifiers
#if os(iOS)
import UIKit
import VisionKit
#endif

/// A picture handed back from work off the main thread (a CGImage is
/// never changed once made).
struct ScanPicture: @unchecked Sendable {
    let image: CGImage
}

/// A finished scan's pages (JPEG files of its own folder), waiting to be
/// arranged and saved.
struct ScannedPages: Identifiable {
    let id = UUID()
    let pages: [URL]
    /// Where New was opened (the folder scans go to when none was used yet).
    let into: String
}

/// A scan's pictures on the device: where pages are kept while arranged,
/// a page made again as turned and cropped, its thumbnail, and the PDF.
enum ScanFiles {
    /// A new folder for one scan's pages (gone with the save sheet).
    static func newFolder() -> URL {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("scan/\(UUID().uuidString)", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }

    /// JPEG data written as numbered pages into a new folder.
    static func keep(_ pages: [Data]) -> [URL] {
        let dir = newFolder()
        return pages.enumerated().compactMap { i, d in
            let f = dir.appendingPathComponent("page-\(i + 1).jpg")
            return (try? d.write(to: f)) == nil ? nil : f
        }
    }

    /// The page's picture turned `turns` quarters clockwise, then cut to
    /// `crop` (fractions of the turned picture).
    static func arranged(_ image: CGImage, turns: Int, crop: ScanCrop) -> CGImage? {
        var turned = image
        if turns % 4 != 0 {
            let w = image.width, h = image.height
            let tw = turns % 2 == 1 ? h : w, th = turns % 2 == 1 ? w : h
            guard let ctx = CGContext(data: nil, width: tw, height: th, bitsPerComponent: 8, bytesPerRow: 0,
                                      space: CGColorSpaceCreateDeviceRGB(),
                                      bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue) else { return nil }
            // Core Graphics' y runs up: a clockwise turn is a negative angle.
            ctx.translateBy(x: CGFloat(tw) / 2, y: CGFloat(th) / 2)
            ctx.rotate(by: -CGFloat(turns % 4) * .pi / 2)
            ctx.draw(image, in: CGRect(x: -CGFloat(w) / 2, y: -CGFloat(h) / 2, width: CGFloat(w), height: CGFloat(h)))
            guard let made = ctx.makeImage() else { return nil }
            turned = made
        }
        if crop.whole { return turned }
        let w = Double(turned.width), h = Double(turned.height)
        let r = CGRect(x: crop.left * w, y: crop.top * h, width: (crop.right - crop.left) * w,
                       height: (crop.bottom - crop.top) * h).integral
        return turned.cropping(to: r)
    }

    /// A page's picture, at most `pixels` on its longer side (nil: full size).
    static func picture(_ file: URL, pixels: Int? = nil) -> CGImage? {
        guard let source = CGImageSourceCreateWithURL(file as CFURL, nil) else { return nil }
        guard let pixels else { return CGImageSourceCreateImageAtIndex(source, 0, nil) }
        let options: [CFString: Any] = [kCGImageSourceCreateThumbnailFromImageAlways: true,
                                        kCGImageSourceCreateThumbnailWithTransform: true,
                                        kCGImageSourceThumbnailMaxPixelSize: pixels]
        return CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary)
    }

    /// The page's file as it is to be saved: the scanner's own when it was
    /// neither turned nor cropped, else made again (JPEG) in `dir`.
    static func saved(_ page: ScanPage, in dir: URL) throws -> URL {
        guard page.changed else { return page.file }
        guard let image = picture(page.file), let made = arranged(image, turns: page.turns, crop: page.crop) else {
            throw CocoaError(.fileReadCorruptFile)
        }
        let out = dir.appendingPathComponent("arranged-\(page.id).jpg")
        guard let dest = CGImageDestinationCreateWithURL(out as CFURL, UTType.jpeg.identifier as CFString, 1, nil) else {
            throw CocoaError(.fileWriteUnknown)
        }
        CGImageDestinationAddImage(dest, made, [kCGImageDestinationLossyCompressionQuality: quality] as CFDictionary)
        guard CGImageDestinationFinalize(dest) else { throw CocoaError(.fileWriteUnknown) }
        return out
    }

    /// The quality pages made again are written at (close to the scanner's).
    static let quality = 0.9

    /// The pages as one PDF at `out`, made by the core (a page per
    /// picture, A4 wide, the pictures carried as they are).
    static func pdf(_ pages: [URL], to out: URL) throws {
        try pdfFromScan(pages: pages.map(\.path), out: out.path)
    }

    /// The pages written to `targets`: one PDF (one target), or each page
    /// as its picture. Pages turned or cropped are made again first.
    static func write(_ pages: [ScanPage], pdf: Bool, to targets: [URL]) throws {
        let work = newFolder()
        defer { try? FileManager.default.removeItem(at: work) }
        let ready = try pages.map { try saved($0, in: work) }
        if pdf {
            try self.pdf(ready, to: targets[0])
        } else {
            for (page, target) in zip(ready, targets) { try FileManager.default.copyItem(at: page, to: target) }
        }
    }
}

#if os(iOS)
/// VisionKit's document camera, its pages (JPEG files) handed to `scanned`.
/// Test builds may stand in pages of their own (TestScan).
struct DocumentCamera: UIViewControllerRepresentable {
    let scanned: ([URL]) -> Void
    @Environment(\.dismiss) private var dismiss

    /// Whether this device can scan (a camera VisionKit supports).
    static var supported: Bool { VNDocumentCameraViewController.isSupported || TestScan.on }

    func makeUIViewController(context: Context) -> UIViewController {
        #if HEARTH_TEST_SEAMS
        if TestScan.on {
            let pages = TestScan.pages()
            // Handed on once the cover is up, as the camera's are.
            Task { @MainActor in
                dismiss()
                scanned(pages)
            }
            return UIViewController()
        }
        #endif
        let c = VNDocumentCameraViewController()
        c.delegate = context.coordinator
        return c
    }

    func updateUIViewController(_ controller: UIViewController, context: Context) {}

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    // VisionKit calls its delegate on the main thread, where the
    // coordinator lives; it does not say so in its declarations yet.
    @MainActor
    final class Coordinator: NSObject, @preconcurrency VNDocumentCameraViewControllerDelegate {
        let parent: DocumentCamera
        init(_ parent: DocumentCamera) { self.parent = parent }

        func documentCameraViewController(_ controller: VNDocumentCameraViewController, didFinishWith scan: VNDocumentCameraScan) {
            let pages = ScanFiles.keep((0..<scan.pageCount).compactMap {
                scan.imageOfPage(at: $0).jpegData(compressionQuality: 0.85)
            })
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

/// The UI tests' stand-in for the document camera (which the simulator
/// does not have): two printed pages a time, each with its number.
enum TestScan {
    static var on: Bool {
        #if HEARTH_TEST_SEAMS
        ProcessInfo.processInfo.environment["HEARTH_TEST_SCAN"] == "1"
        #else
        false
        #endif
    }

    #if HEARTH_TEST_SEAMS && os(iOS)
    @MainActor private static var made = 0

    @MainActor static func pages() -> [URL] {
        let shades: [UIColor] = [.init(white: 0.97, alpha: 1), .init(red: 0.91, green: 0.94, blue: 0.98, alpha: 1)]
        let size = CGSize(width: 620, height: 877)
        let data = (0..<2).compactMap { _ -> Data? in
            made += 1
            let n = made
            let image = UIGraphicsImageRenderer(size: size).image { ctx in
                shades[n % shades.count].setFill()
                ctx.fill(CGRect(origin: .zero, size: size))
                UIColor.darkGray.setFill()
                for line in 0..<14 { ctx.fill(CGRect(x: 60, y: 90 + line * 40, width: line % 5 == 4 ? 270 : 500, height: 14)) }
                ("\(n)" as NSString).draw(at: CGPoint(x: 270, y: 680), withAttributes: [.font: UIFont.systemFont(ofSize: 120)])
            }
            return image.jpegData(compressionQuality: 0.85)
        }
        return ScanFiles.keep(data)
    }
    #endif
}

/// Scan's one screen: the pages' grid, then the save form.
struct ScanSaveView: View {
    let scan: ScannedPages
    let files: FilesModel
    let done: () -> Void
    @AppStorage("scan.lastFolder") private var lastFolder = ""
    @State private var pages = ScanPages()
    @State private var name = ScanNames.defaultName()
    @FocusState private var nameFocused: Bool
    /// The whole suggested name is selected once the field has focus, so
    /// typing replaces it, as Office's name fields do. At the largest
    /// text sizes the name fills the field, a touch puts the caret inside
    /// it, and what was typed joined the half that stayed.
    @State private var nameSelection: TextSelection?
    @State private var pdf = true
    @State private var folder = "/"
    @State private var problem: String?
    @State private var saving = false
    /// The page whose tools are shown, and the one being cropped.
    @State private var chosen: ScanPage?
    @State private var cropping: ScanPage?
    @State private var scanningMore = false

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    ScanGrid(pages: pages, chosen: $chosen, addMore: addMore)
                }
                Section {
                    TextField("Name", text: $name, selection: $nameSelection)
                        .focused($nameFocused)
                        .onChange(of: nameFocused) { _, focused in
                            if focused { nameSelection = TextSelection(range: name.startIndex..<name.endIndex) }
                        }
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
            }
            .accessibilityIdentifier("scan.screen")
            .navigationTitle("Save scan")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel", action: close) }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save") { Task { await save() } }
                        .disabled(saving || pages.pages.isEmpty)
                        .accessibilityIdentifier("scan.save")
                }
            }
            .confirmationDialog("Page", isPresented: Binding(get: { chosen != nil }, set: { if !$0 { chosen = nil } }),
                                presenting: chosen) { page in
                Button("Rotate") { pages.turn(page.id) }.accessibilityIdentifier("scan.rotate")
                Button("Crop") { cropping = page }.accessibilityIdentifier("scan.crop")
                Button("Delete", role: .destructive) { pages.delete(page.id) }.accessibilityIdentifier("scan.delete")
            }
            .sheet(item: $cropping) { page in
                ScanCropView(page: page) { pages.crop(page.id, to: $0) }
            }
            #if os(iOS)
            .fullScreenCover(isPresented: $scanningMore) {
                DocumentCamera { more in pages.add(more) }.ignoresSafeArea()
            }
            #endif
            .onAppear {
                folder = lastFolder.isEmpty ? scan.into : lastFolder
                if pages.pages.isEmpty { pages.add(scan.pages) }
            }
        }
    }

    /// Add pages: the scanner again, its pages after these (iPhone and
    /// iPad, where there is a scanner).
    private var addMore: (() -> Void)? {
        #if os(iOS)
        { scanningMore = true }
        #else
        nil
        #endif
    }

    private func close() {
        forget()
        done()
    }

    /// The scan's pictures go with the sheet (what is saved is staged).
    private func forget() {
        let dirs = Set((pages.pages.map(\.file) + scan.pages).map { $0.deletingLastPathComponent() })
        for dir in dirs { try? FileManager.default.removeItem(at: dir) }
    }

    /// The PDF (or each page as a picture) staged and queued into the
    /// folder; the pictures are worked off the main thread.
    private func save() async {
        saving = true
        defer { saving = false }
        let arranged = pages.pages
        let pdf = self.pdf
        do {
            let targets = try pdf
                ? [files.stagingFile(named: ScanNames.fileName(name, pdf: true))]
                : arranged.indices.map {
                    try files.stagingFile(named: ScanNames.fileName(name, pdf: false, page: arranged.count > 1 ? $0 + 1 : nil))
                }
            try await Task.detached { try ScanFiles.write(arranged, pdf: pdf, to: targets) }.value
            for file in targets { files.upload(staged: file, into: folder) }
            lastFolder = folder
            close()
        } catch {
            problem = CoreErrors.message(error)
        }
    }
}

/// The pages in a grid: dragged to reorder (or moved by VoiceOver's
/// actions), tapped for their tools, Add pages last.
private struct ScanGrid: View {
    let pages: ScanPages
    @Binding var chosen: ScanPage?
    let addMore: (() -> Void)?

    var body: some View {
        LazyVGrid(columns: [GridItem(.adaptive(minimum: 96), spacing: 12)], spacing: 12) {
            ForEach(Array(pages.pages.enumerated()), id: \.element.id) { i, page in
                Button { chosen = page } label: {
                    VStack(spacing: 4) {
                        ScanThumb(page: page)
                        Text("\(i + 1)").font(.caption).foregroundStyle(.secondary)
                    }
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Page \(i + 1)")
                .accessibilityIdentifier("scan.page.\(i + 1)")
                .accessibilityAction(named: "Move earlier") { if i > 0 { pages.move(from: i, to: i - 1) } }
                .accessibilityAction(named: "Move later") { pages.move(from: i, to: i + 1) }
                .draggable(String(page.id)) { ScanThumb(page: page).frame(width: 80) }
                .dropDestination(for: String.self) { items, _ in
                    guard let id = items.first.flatMap({ Int($0) }) else { return false }
                    withAnimation { pages.move(id, onto: page.id) }
                    return true
                }
            }
            if let addMore {
                Button(action: addMore) {
                    VStack(spacing: 4) {
                        RoundedRectangle(cornerRadius: 8)
                            .strokeBorder(style: StrokeStyle(lineWidth: 1, dash: [5]))
                            .foregroundStyle(.secondary)
                            .aspectRatio(0.75, contentMode: .fit)
                            .overlay { Image("ic_add").foregroundStyle(.tint) }
                        Text("Add pages").font(.caption).foregroundStyle(.tint)
                    }
                    // The whole tile takes the touch. A plain button is
                    // touched only where its label draws, and a dashed
                    // outline draws no inside: only the plus, the words and
                    // the dashes answered. At the largest text the words
                    // push the tile's middle off the plus into the empty
                    // inside, so a tap there did nothing.
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityIdentifier("scan.add")
            }
        }
        .padding(.vertical, 6)
        .accessibilityIdentifier("scan.grid")
    }
}

/// A page's thumbnail as arranged (turned and cropped).
private struct ScanThumb: View {
    let page: ScanPage
    @State private var image: CGImage?

    var body: some View {
        RoundedRectangle(cornerRadius: 8)
            .fill(.quaternary)
            .aspectRatio(0.75, contentMode: .fit)
            .overlay {
                if let image {
                    Image(decorative: image, scale: 1).resizable().scaledToFit()
                }
            }
            .clipShape(RoundedRectangle(cornerRadius: 8))
            .overlay { RoundedRectangle(cornerRadius: 8).strokeBorder(.separator, lineWidth: 0.5) }
            .accessibilityIdentifier("scan.file.\(page.file.lastPathComponent)")
            .task(id: page) {
                let p = page
                image = await Task.detached {
                    ScanFiles.picture(p.file, pixels: 360).flatMap { ScanFiles.arranged($0, turns: p.turns, crop: p.crop) }.map(ScanPicture.init)
                }.value?.image
            }
    }
}

/// A page's crop: the page as turned with a frame over it, moved by its
/// corners.
private struct ScanCropView: View {
    let page: ScanPage
    let cropped: (ScanCrop) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var image: CGImage?
    @State private var crop = ScanCrop()

    var body: some View {
        NavigationStack {
            GeometryReader { geo in
                if let image {
                    let fit = fitted(CGSize(width: image.width, height: image.height), in: geo.size)
                    ZStack(alignment: .topLeading) {
                        Image(decorative: image, scale: 1).resizable().frame(width: fit.width, height: fit.height)
                        frame(fit)
                    }
                    .frame(width: fit.width, height: fit.height)
                    .position(x: geo.size.width / 2, y: geo.size.height / 2)
                }
            }
            .padding(24)
            // A container of its own, so its identifier does not pass down
            // to the corner handles (a plain container's identifier names
            // every child) and they keep theirs.
            .accessibilityElement(children: .contain)
            .accessibilityIdentifier("scan.crop.screen")
            .navigationTitle("Crop")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { cropped(crop); dismiss() }.accessibilityIdentifier("scan.crop.done")
                }
            }
            .task {
                crop = page.crop
                let p = page
                image = await Task.detached {
                    ScanFiles.picture(p.file, pixels: 1400).flatMap { ScanFiles.arranged($0, turns: p.turns, crop: ScanCrop()) }.map(ScanPicture.init)
                }.value?.image
            }
        }
    }

    /// The kept part's outline, the rest dimmed, a handle at each corner.
    private func frame(_ size: CGSize) -> some View {
        let r = CGRect(x: crop.left * size.width, y: crop.top * size.height,
                       width: (crop.right - crop.left) * size.width, height: (crop.bottom - crop.top) * size.height)
        return ZStack(alignment: .topLeading) {
            Path { p in
                p.addRect(CGRect(origin: .zero, size: size))
                p.addRect(r)
            }
            .fill(.black.opacity(0.45), style: FillStyle(eoFill: true))
            Rectangle().strokeBorder(.white, lineWidth: 2).frame(width: r.width, height: r.height).offset(x: r.minX, y: r.minY)
            handle("tl", at: CGPoint(x: r.minX, y: r.minY), size) { c, x, y in c.left = x; c.top = y }
            handle("tr", at: CGPoint(x: r.maxX, y: r.minY), size) { c, x, y in c.right = x; c.top = y }
            handle("bl", at: CGPoint(x: r.minX, y: r.maxY), size) { c, x, y in c.left = x; c.bottom = y }
            handle("br", at: CGPoint(x: r.maxX, y: r.maxY), size) { c, x, y in c.right = x; c.bottom = y }
        }
        .coordinateSpace(.named("crop"))
    }

    /// A corner's handle: dragged, it sets its two edges (as fractions).
    private func handle(_ corner: String, at p: CGPoint, _ size: CGSize,
                        _ set: @escaping (inout ScanCrop, Double, Double) -> Void) -> some View {
        Circle()
            .fill(.white)
            .overlay { Circle().strokeBorder(.tint, lineWidth: 2) }
            .frame(width: 28, height: 28)
            .contentShape(Rectangle().inset(by: -10))
            .position(p)
            .gesture(DragGesture(coordinateSpace: .named("crop")).onChanged { g in
                var c = crop
                set(&c, Double(g.location.x / size.width), Double(g.location.y / size.height))
                crop = c.clamped
            })
            // A shape is no element on its own: the handle is made one, so
            // it can be found and named.
            .accessibilityElement()
            .accessibilityLabel("Crop corner")
            .accessibilityIdentifier("scan.crop.\(corner)")
    }

    /// The largest size of `image`'s shape that fits `space`.
    private func fitted(_ image: CGSize, in space: CGSize) -> CGSize {
        let s = min(space.width / image.width, space.height / image.height)
        return CGSize(width: image.width * s, height: image.height * s)
    }
}
