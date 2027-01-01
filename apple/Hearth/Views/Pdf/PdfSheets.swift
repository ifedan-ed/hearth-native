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

/// The contents (the PDF's outline) as a tree, as the web's Contents
/// (ui/outline): the top level expanded and the rest folded, a chevron to
/// fold each entry, Expand all and Collapse all, a filter over the list
/// (case and accents ignored) showing each match with its path and its
/// words marked, and the entry being read marked and scrolled to. A tap
/// goes there. The list is a List, so only the rows on screen are made,
/// however long the book; the tree's work is OutlineTree's (HearthKit).
struct PdfOutlineSheet: View {
    let tree: OutlineTree
    /// The entry being read, when known.
    let current: Int?
    let pick: (Int) -> Void
    @State private var open: Set<Int>
    @State private var query = ""
    @Environment(\.colours) private var colours

    init(tree: OutlineTree, current: Int?, pick: @escaping (Int) -> Void) {
        self.tree = tree
        self.current = current
        self.pick = pick
        var open = tree.firstOpen
        if let c = current { open = tree.withPath(open, to: c) }
        _open = State(initialValue: open)
    }

    var body: some View {
        let hits = query.trimmingCharacters(in: .whitespaces).isEmpty ? nil : tree.filter(query)
        let rows = hits?.rows ?? tree.visible(open)
        NavigationStack {
            ScrollViewReader { proxy in
                List(rows, id: \.self) { i in row(i, hits: hits) }
                    .listStyle(.plain)
                    .overlay { if let hits, hits.count == 0 { Text("None found").foregroundStyle(.secondary) } }
                    .onAppear { if let c = current { proxy.scrollTo(c, anchor: .center) } }
            }
            .navigationTitle("Contents")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always), prompt: "Filter")
            #else
            .searchable(text: $query, prompt: "Filter")
            #endif
            .toolbar {
                if tree.nested && hits == nil {
                    ToolbarItem(placement: .primaryAction) {
                        Menu {
                            Button("Expand all") { open = tree.allOpen }
                                .accessibilityIdentifier("pdf.outline.expandAll")
                            Button("Collapse all") { open = [] }
                                .accessibilityIdentifier("pdf.outline.collapseAll")
                        } label: { Image("ic_more") }
                            .accessibilityLabel("More")
                            .accessibilityIdentifier("pdf.outline.more")
                    }
                }
            }
        }
        .presentationDetents([.medium, .large])
        #if os(macOS)
        .frame(minWidth: 420, minHeight: 420)
        #endif
    }

    /// One entry: indented by its depth, its chevron (when it has entries
    /// under it and no filter shows them all), its title with a filter's
    /// words marked, and its page.
    private func row(_ i: Int, hits: OutlineTree.Hits?) -> some View {
        let kids = tree.hasKids(i) && hits == nil
        let isOpen = open.contains(i)
        let here = i == current
        return HStack(spacing: 4) {
            if kids {
                Button {
                    withAnimation(.snappy) { if isOpen { open.remove(i) } else { open.insert(i) } }
                } label: {
                    Image("ic_chevron_right")
                        .rotationEffect(.degrees(isOpen ? 90 : 0))
                        .foregroundStyle(.secondary)
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.borderless)
                .accessibilityLabel(isOpen ? "Collapse \(tree.titles[i])" : "Expand \(tree.titles[i])")
                .accessibilityIdentifier("pdf.outline.fold.\(i)")
            } else {
                Color.clear.frame(width: 44, height: 44).accessibilityHidden(true)
            }
            Button { pick(i) } label: {
                HStack {
                    Text(title(i, marks: hits?.marks[i]))
                        .lineLimit(1)
                        .fontWeight(here ? .semibold : .regular)
                    Spacer(minLength: 8)
                    if let p = tree.pages[i] { Text("\(p + 1)").font(.callout.monospacedDigit()).foregroundStyle(.secondary) }
                }
                .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
                .contentShape(Rectangle())
            }
            .buttonStyle(.borderless)
            .tint(.primary)
            .disabled(tree.pages[i] == nil)
            .accessibilityAddTraits(here ? .isSelected : [])
            .accessibilityIdentifier("pdf.outline.\(i)")
        }
        .padding(.leading, CGFloat(min(tree.depth[i], 12)) * 16)
        .listRowInsets(EdgeInsets(top: 0, leading: 4, bottom: 0, trailing: 16))
        .listRowBackground(here ? Color(colours.accentSoft) : nil)
        .foregroundStyle(here ? Color(colours.accentSoftText) : Color.primary)
        .id(i)
    }

    /// The title with the filter's words marked.
    private func title(_ i: Int, marks: [Range<String.Index>]?) -> AttributedString {
        let t = tree.titles[i]
        var out = AttributedString(t)
        for r in marks ?? [] {
            guard let lo = AttributedString.Index(r.lowerBound, within: out), let hi = AttributedString.Index(r.upperBound, within: out) else { continue }
            out[lo..<hi].backgroundColor = Color(colours.accentSoft)
            out[lo..<hi].inlinePresentationIntent = .stronglyEmphasized
            // Underlined too: on the marked row the fill is the row's own.
            out[lo..<hi].underlineStyle = .single
        }
        return out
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
    /// "Show name and date on the signature": the name and date beside the
    /// picture in a certificate signature's box, or the picture alone. The
    /// person's last choice, kept on the device (on at first).
    private(set) var nameDate = UserDefaults.standard.object(forKey: PdfSignState.nameDateKey) as? Bool ?? true
    static let nameDateKey = "signing.nameDate"

    /// Sets "Show name and date" and remembers it for the next signing.
    func setNameDate(_ on: Bool) {
        nameDate = on
        UserDefaults.standard.set(on, forKey: Self.nameDateKey)
    }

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
            if state.with != .picture {
                Toggle("Show name and date on the signature", isOn: Binding(get: { state.nameDate }, set: { state.setNameDate($0) }))
                    .font(.subheadline)
                    .accessibilityIdentifier("pdf.sign.nameDate")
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
                                .accessibilityLabel("Saved signature")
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
            .accessibilityElement(children: .contain)
            .accessibilityIdentifier("pdf.sign.sheet")
            .navigationTitle("Signature")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
            }
        }
        .presentationDetents([.medium, .large])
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
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("Draw signature")
            .accessibilityHint("Choose Type to enter your name with the keyboard.")
            .accessibilityIdentifier("pdf.sign.pad")
            HStack {
                Button("Clear") { strokes = [] }
                    .accessibilityIdentifier("pdf.sign.clear")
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
