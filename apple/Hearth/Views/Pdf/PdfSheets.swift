// The PDF screen's sheets and signing: the pages as small pictures, the
// contents, and signing oneself as the web's Sign a PDF (SignYourself):
// the signature (one saved on Hearth, the default first, or one drawn or
// typed now and saved there too), its place on a page (a press puts it
// there; 170 by 56 points, about 6 by 2 cm, as the web), the certificate
// (the person's own, Hearth's, or the picture alone), and Sign. Hearth
// makes the signature and keeps its record (docs/signing-legal.md).

import HearthCore
import HearthKit
import PDFKit
import SwiftUI

/// The pages as small pictures, the one in view marked; a tap goes there.
struct PdfPagesSheet: View {
    let url: URL?
    let version: Int
    let count: Int
    let current: Int
    let pick: (Int) -> Void
    @State private var doc: PDFDocument?

    var body: some View {
        NavigationStack {
            ScrollView {
                LazyVGrid(columns: [GridItem(.adaptive(minimum: 104), spacing: 12)], spacing: 12) {
                    ForEach(0..<count, id: \.self) { i in
                        Button { pick(i) } label: {
                            VStack(spacing: 4) {
                                Thumb(doc: doc, index: i)
                                    .overlay(Rectangle().strokeBorder(i == current ? Color.accentColor : Color.secondary.opacity(0.3),
                                                                      lineWidth: i == current ? 2 : 1))
                                Text("\(i + 1)").font(.caption)
                            }
                        }
                        .buttonStyle(.plain)
                        .accessibilityIdentifier("pdf.thumb.\(i)")
                    }
                }
                .padding()
            }
            .navigationTitle("Pages")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
        }
        .presentationDetents([.medium, .large])
        .task(id: version) {
            if let url, let data = try? Data(contentsOf: url) { doc = PDFDocument(data: data) }
        }
        #if os(macOS)
        .frame(minWidth: 520, minHeight: 480)
        #endif
    }

    /// One page's picture.
    private struct Thumb: View {
        let doc: PDFDocument?
        let index: Int

        var body: some View {
            if let page = doc?.page(at: index) {
                let size = page.bounds(for: .cropBox).applying(page.transform(for: .cropBox)).size
                Image(platform: page.thumbnail(of: CGSize(width: 208, height: 208 * size.height / max(size.width, 1)), for: .cropBox))
                    .resizable()
                    .aspectRatio(size.width / max(size.height, 1), contentMode: .fit)
                    .background(Color.white)
            } else {
                Rectangle().fill(Color.white).aspectRatio(0.77, contentMode: .fit)
            }
        }
    }
}

extension Image {
    #if os(iOS)
    init(platform: UIImage) { self.init(uiImage: platform) }
    #else
    init(platform: NSImage) { self.init(nsImage: platform) }
    #endif
}

/// The outline (bookmarks), indented by depth; a tap goes there.
struct PdfOutlineSheet: View {
    let outline: [PdfOutlineEntry]
    let pick: (PdfOutlineEntry) -> Void

    var body: some View {
        NavigationStack {
            List(Array(outline.enumerated()), id: \.offset) { i, e in
                Button { pick(e) } label: {
                    HStack {
                        Text(e.title).lineLimit(2)
                        Spacer()
                        if let p = e.page { Text("\(p + 1)").foregroundStyle(.secondary) }
                    }
                    .padding(.leading, CGFloat(e.depth) * 16)
                }
                .disabled(e.page == nil)
                .accessibilityIdentifier("pdf.outline.\(i)")
            }
            .navigationTitle("Contents")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
        }
        .presentationDetents([.medium, .large])
        #if os(macOS)
        .frame(minWidth: 420, minHeight: 420)
        #endif
    }
}

/// Signing's state while the signature is placed.
@MainActor
@Observable
final class PdfSignState {
    /// The chosen saved signature.
    var signature: Int64?
    /// Where it goes: a box on a page, or the form's own signature field
    /// (its `field`, the box then the field's).
    var place: SignPlace?
    var certificates: SignCertificates?
    var with: SignWith = .picture
    var busy = false

    /// The signature's size, in points (as the web's).
    static let width = 170.0
    static let height = 56.0

    /// Puts the signature's box with its middle at (`x`, `y`) on `page`,
    /// inside the page.
    func placeAt(page: Int, x: Double, y: Double, pageWidth: Double, pageHeight: Double) {
        let w = min(Self.width, pageWidth), h = min(Self.height, pageHeight)
        place = SignPlace(page: UInt32(page), x: min(max(0, x - w / 2), pageWidth - w), y: min(max(0, y - h / 2), pageHeight - h),
                          width: w, height: h, field: nil)
    }

    /// Puts the signature into the form's signature field `f`: its box.
    func placeIn(_ f: PdfSignatureField) {
        place = SignPlace(page: f.page, x: f.rect.x0, y: f.rect.y0, width: f.rect.x1 - f.rect.x0, height: f.rect.y1 - f.rect.y0,
                          field: f.name)
    }
}

/// The bar while placing: the certificate and Sign.
struct PdfSignBar: View {
    let state: PdfSignState
    let onSign: () -> Void
    let onCancel: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                ForEach(choices, id: \.0) { w, label in
                    Button { state.with = w } label: {
                        Text(label).padding(.horizontal, 12).padding(.vertical, 6)
                            .background(state.with == w ? Color.accentColor.opacity(0.2) : Color.secondary.opacity(0.1), in: Capsule())
                    }
                    .buttonStyle(.plain)
                    .accessibilityAddTraits(state.with == w ? .isSelected : [])
                    .accessibilityIdentifier("pdf.sign.with.\(label)")
                }
            }
            HStack {
                Button("Cancel", action: onCancel)
                Spacer()
                Button("Sign", action: onSign)
                    .buttonStyle(.borderedProminent)
                    .disabled(state.place == nil || state.busy)
                    .accessibilityIdentifier("pdf.sign.go")
            }
        }
        .padding(12)
        .background(.bar)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("pdf.sign.bar")
    }

    private var choices: [(SignWith, String)] {
        var out: [(SignWith, String)] = []
        if state.certificates?.own == true { out.append((.own, "My certificate")) }
        if state.certificates?.hearth == true { out.append((.hearth, "Hearth certificate")) }
        out.append((.picture, "Picture only"))
        return out
    }
}

/// Picks or makes the signature: the saved ones, or one drawn or typed.
struct PdfSignatureSheet: View {
    let core: any HearthProtocol
    let chosen: (Int64) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var saved: [(Int64, PlatformImage)] = []
    @State private var loaded = false
    @State private var making: SignatureSource?
    @State private var strokes: [[CGPoint]] = []
    @State private var current: [CGPoint] = []
    @State private var name = ""
    @State private var problem: String?

    var body: some View {
        NavigationStack {
            VStack(alignment: .leading, spacing: 16) {
                if !saved.isEmpty && making == nil {
                    ScrollView(.horizontal) {
                        HStack(spacing: 12) {
                            ForEach(saved, id: \.0) { id, picture in
                                Button { chosen(id) } label: {
                                    Image(platform: picture).resizable().scaledToFit()
                                        .frame(width: 160, height: 64)
                                        .padding(6)
                                        .background(Color.white, in: RoundedRectangle(cornerRadius: 12))
                                }
                                .buttonStyle(.plain)
                                .accessibilityIdentifier("pdf.signature.\(id)")
                            }
                        }
                    }
                }
                if loaded {
                    Picker("", selection: $making) {
                        Text("Draw").tag(SignatureSource?.some(.drawn))
                        Text("Type").tag(SignatureSource?.some(.typed))
                    }
                    .pickerStyle(.segmented)
                    .accessibilityIdentifier("pdf.sign.kind")
                }
                switch making {
                case .drawn: drawPad
                case .typed: typePad
                case nil: EmptyView()
                }
                if let problem { Text(problem).foregroundStyle(.red) }
                Spacer()
            }
            .padding()
            .navigationTitle("Signature")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
            }
        }
        .presentationDetents([.medium, .large])
        .accessibilityIdentifier("pdf.sign.sheet")
        .task { await load() }
        #if os(macOS)
        .frame(minWidth: 480, minHeight: 420)
        #endif
    }

    private var drawPad: some View {
        VStack(alignment: .leading) {
            Canvas { ctx, _ in
                for s in strokes + [current] where s.count > 1 {
                    ctx.stroke(Path { p in p.addLines(s) }, with: .color(.black), style: StrokeStyle(lineWidth: 3, lineCap: .round, lineJoin: .round))
                }
            }
            .frame(height: 160)
            .background(Color.white, in: RoundedRectangle(cornerRadius: 12))
            .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(Color.secondary.opacity(0.3)))
            .gesture(DragGesture(minimumDistance: 0)
                .onChanged { current.append($0.location) }
                .onEnded { _ in strokes.append(current); current = [] })
            .accessibilityIdentifier("pdf.sign.pad")
            HStack {
                Button("Clear") { strokes = [] }
                Spacer()
                Button("Use") { keep(drawnPng(), .drawn) }
                    .buttonStyle(.borderedProminent)
                    .disabled(strokes.allSatisfy { $0.count < 2 })
                    .accessibilityIdentifier("pdf.sign.use")
            }
        }
    }

    private var typePad: some View {
        VStack(alignment: .leading) {
            TextField("Name", text: $name)
                .textFieldStyle(.roundedBorder)
                .accessibilityIdentifier("pdf.sign.name")
            Text(name).font(.custom(Self.handwriting, size: 40)).frame(height: 64)
            Button("Use") { keep(typedPng(), .typed) }
                .buttonStyle(.borderedProminent)
                .disabled(name.trimmingCharacters(in: .whitespaces).isEmpty)
                .accessibilityIdentifier("pdf.sign.use")
        }
    }

    /// A handwriting face the system has.
    private static let handwriting = "Snell Roundhand"

    private func load() async {
        do {
            let marks = try await core.savedSignatures().filter { $0.role == .signature }.sorted { $0.isDefault && !$1.isDefault }
            for m in marks {
                let path = try await core.signaturePicture(id: m.id)
                if let image = PlatformImage(contentsOfFile: path) { saved.append((m.id, image)) }
            }
        } catch {
            problem = CoreErrors.message(error)
        }
        loaded = true
        if saved.isEmpty && problem == nil { making = .drawn }
    }

    private func keep(_ png: Data?, _ source: SignatureSource) {
        guard let png else { return }
        Task {
            do {
                chosen(try await core.addSignature(role: .signature, source: source, png: png))
            } catch {
                problem = CoreErrors.message(error)
            }
        }
    }

    /// The drawn strokes as a PNG on a clear ground, cropped to them.
    @MainActor private func drawnPng() -> Data? {
        let pts = strokes.flatMap { $0 }
        guard let x0 = pts.map(\.x).min(), let x1 = pts.map(\.x).max(), let y0 = pts.map(\.y).min(), let y1 = pts.map(\.y).max() else { return nil }
        let pad = 8.0
        let size = CGSize(width: x1 - x0 + 2 * pad, height: y1 - y0 + 2 * pad)
        let picture = Canvas { ctx, _ in
            for s in strokes where s.count > 1 {
                ctx.stroke(Path { p in p.addLines(s.map { CGPoint(x: $0.x - x0 + pad, y: $0.y - y0 + pad) }) },
                           with: .color(.black), style: StrokeStyle(lineWidth: 3, lineCap: .round, lineJoin: .round))
            }
        }
        .frame(width: size.width, height: size.height)
        return png(of: picture)
    }

    /// The typed name in the handwriting face, as a PNG.
    @MainActor private func typedPng() -> Data? {
        png(of: Text(name.trimmingCharacters(in: .whitespaces)).font(.custom(Self.handwriting, size: 48)).foregroundStyle(.black).padding(8))
    }

    @MainActor private func png(of view: some View) -> Data? {
        let r = ImageRenderer(content: view)
        r.scale = 2
        #if os(iOS)
        return r.uiImage?.pngData()
        #else
        guard let cg = r.cgImage else { return nil }
        return NSBitmapImageRep(cgImage: cg).representation(using: .png, properties: [:])
        #endif
    }
}
