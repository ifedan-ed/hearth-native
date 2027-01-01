// The note's tools: the floating bar above the keyboard (Aa, checklist,
// table, attach, drawing), the format sheet Aa opens (Apple Notes' own:
// Title, Heading, Subheading, Body, Monostyled; bold, italic, underline,
// strikethrough, highlight; bulleted and numbered lists, indent, quote),
// the attach menu's sources, and the Mac's toolbar version of the bar.

import HearthCore
import HearthKit
import PhotosUI
import SwiftUI
import UniformTypeIdentifiers

/// What Attach adds.
enum NoteAttachKind: String, Identifiable {
    case photos, camera, scan, file
    var id: String { rawValue }
}

#if os(iOS)
/// Time asked of the system to go on for a while after the app is left;
/// given back when the work or the time is over.
@MainActor
private final class BackgroundTime {
    private var id = UIBackgroundTaskIdentifier.invalid

    init(_ name: String) {
        id = UIApplication.shared.beginBackgroundTask(withName: name) { [weak self] in
            MainActor.assumeIsolated { self?.end() }
        }
    }

    func end() {
        guard id != .invalid else { return }
        UIApplication.shared.endBackgroundTask(id)
        id = .invalid
    }
}
#endif

/// The floating bar: a capsule of five tools, glass, as Apple Notes'.
struct FormatBar: View {
    let controller: NoteEditorController
    @Binding var attach: NoteAttachKind?
    @Environment(\.colours) private var colours

    var body: some View {
        HStack(spacing: 0) {
            item("ic_note_format", "Format", "note.bar.format") { controller.toggleFormat() }
            item("ic_note_checklist", "Checklist", "note.bar.checklist") { controller.toggleList(.checklist) }
            item("ic_note_table", "Table", "note.bar.table") { controller.insertBlock(NoteLines.newTable()) }
            Menu {
                AttachMenu(attach: $attach)
            } label: {
                HearthIcon(name: "ic_note_attach", size: 24)
                    .frame(maxWidth: .infinity, minHeight: 48)
                    .contentShape(Rectangle())
            }
            .accessibilityLabel("Attach")
            .accessibilityIdentifier("note.bar.attach")
            item("ic_note_draw", "Drawing", "note.bar.draw") { newDrawing() }
        }
        .foregroundStyle(Color(colours.text))
        .padding(.horizontal, 8)
        .frame(height: 52)
        .glassEffect(.regular.interactive(), in: Capsule())
        .padding(.horizontal, 12)
        .padding(.bottom, 6)
        .disabled(!controller.session.canEdit)
    }

    private func item(_ icon: String, _ label: String, _ id: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HearthIcon(name: icon, size: 24)
                .frame(maxWidth: .infinity, minHeight: 48)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(label)
        .accessibilityIdentifier(id)
    }

    private func newDrawing() {
        NoteDrawings.new(controller)
    }
}

/// A new drawing as wide as the note's column, put in at the caret and
/// opened in the drawing editor.
@MainActor
enum NoteDrawings {
    static func new(_ c: NoteEditorController) {
        let column = Double(max(240, c.textView.bounds.width - 40))
        Task {
            do {
                let src = try await c.session.newInk(column: column)
                c.insertBlock(.make(.ink, src: src))
                c.drawing = src
            } catch {
                c.onProblem?(CoreErrors.message(error))
            }
        }
    }
}

/// Attach's choices.
struct AttachMenu: View {
    @Binding var attach: NoteAttachKind?

    var body: some View {
        Button { attach = .photos } label: { Label { Text("Choose Photo") } icon: { Image("ic_image") } }
            .accessibilityIdentifier("note.attach.photos")
        #if os(iOS)
        if CameraPicker.supported {
            Button { attach = .camera } label: { Label { Text("Take Photo") } icon: { Image("ic_camera") } }
                .accessibilityIdentifier("note.attach.camera")
        }
        if DocumentCamera.supported {
            Button { attach = .scan } label: { Label { Text("Scan Documents") } icon: { Image("ic_scan") } }
                .accessibilityIdentifier("note.attach.scan")
        }
        #endif
        Button { attach = .file } label: { Label { Text("Choose File") } icon: { Image("ic_file") } }
            .accessibilityIdentifier("note.attach.file")
    }
}

/// The format panel: Apple Notes' Aa, shown in the keyboard's place (the
/// text view's input view), so the text keeps the caret and the panel
/// never sits behind the keyboard.
struct FormatPanel: View {
    let controller: NoteEditorController
    @Environment(\.colours) private var colours

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                Text("Format").font(.headline)
                Spacer()
                Button(role: .close) { controller.toggleFormat() } label: { Image("ic_close") }
                    .accessibilityIdentifier("format.close")
            }
            FormatControls(controller: controller)
        }
        .padding(.horizontal, 20)
        .padding(.top, 18)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .background(Color(colours.page))
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("format.sheet")
    }
}

/// The format sheet's rows (also the Mac's format popover).
struct FormatControls: View {
    let controller: NoteEditorController
    @Environment(\.colours) private var colours

    var body: some View {
        let line = controller.caretLine
        let style = line.flatMap(NoteTextStyle.of)
        VStack(alignment: .leading, spacing: 12) {
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    ForEach(NoteTextStyle.allCases, id: \.self) { s in
                        Button { controller.setStyle(s) } label: {
                            Text(s.label)
                                .font(font(s))
                                .lineLimit(1)
                                .padding(.horizontal, 14)
                                .frame(minHeight: 40)
                                .foregroundStyle(Color(style == s ? colours.accentSoftText : colours.text))
                                .background(Color(style == s ? colours.accentSoft : colours.fill), in: Capsule())
                        }
                        .buttonStyle(.plain)
                        .accessibilityAddTraits(style == s ? .isSelected : [])
                        .accessibilityIdentifier("format.\(s.rawValue)")
                    }
                }
            }
            HStack(spacing: 8) {
                group {
                    mark(.bold, "ic_note_bold", "Bold")
                    mark(.italic, "ic_note_italic", "Italic")
                    mark(.underline, "ic_note_underline", "Underline")
                    mark(.strike, "ic_note_strike", "Strikethrough")
                }
                group { mark(.highlight, "ic_note_highlight", "Highlight") }
            }
            HStack(spacing: 8) {
                group {
                    list(.bullet, "ic_note_bullets", "Bulleted List")
                    list(.numbered, "ic_note_numbers", "Numbered List")
                    list(.checklist, "ic_note_checklist", "Checklist")
                }
                group {
                    tool("ic_note_outdent", "Outdent", on: false) { controller.indent(-1) }
                    tool("ic_note_indent", "Indent", on: false) { controller.indent(1) }
                }
                group { tool("ic_note_quote", "Quote", on: (line?.quote ?? 0) > 0) { controller.toggleQuote() } }
            }
        }
    }

    /// A row of tools on one soft rounded ground, as the sheet's groups.
    private func group<Content: View>(@ViewBuilder _ content: () -> Content) -> some View {
        HStack(spacing: 0) { content() }
            .background(Color(colours.fill), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
    }

    private func mark(_ m: NoteMarks, _ icon: String, _ label: String) -> some View {
        tool(icon, label, on: controller.caretMarks.contains(m)) { controller.toggleMark(m) }
    }

    private func list(_ l: NoteListStyle, _ icon: String, _ label: String) -> some View {
        let on = controller.caretLine.map { $0.kind == NoteLines.toggled(.make(.paragraph), l).kind && !$0.cont } ?? false
        return tool(icon, label, on: on) { controller.toggleList(l) }
    }

    private func tool(_ icon: String, _ label: String, on: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HearthIcon(name: icon, size: 22)
                .frame(minWidth: 44, minHeight: 44)
                .foregroundStyle(Color(on ? colours.accentSoftText : colours.text))
                .background(on ? Color(colours.accentSoft) : .clear, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                .padding(2)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(label)
        .accessibilityAddTraits(on ? .isSelected : [])
        .accessibilityIdentifier("format.\(label.lowercased().replacingOccurrences(of: " ", with: "-"))")
    }

    private func font(_ s: NoteTextStyle) -> Font {
        switch s {
        case .title: .title3.bold()
        case .heading: .headline
        case .subheading: .subheadline.weight(.semibold)
        case .body: .body
        case .mono: .system(.body, design: .monospaced)
        }
    }
}

#if os(macOS)
/// The Mac's version of the bar, in the window's toolbar.
struct MacFormatTools: View {
    let controller: NoteEditorController
    @Binding var attach: NoteAttachKind?
    @State private var formatShown = false

    var body: some View {
        Button { formatShown = true } label: { Image("ic_note_format") }
            .accessibilityLabel("Format")
            .accessibilityIdentifier("note.bar.format")
            .popover(isPresented: $formatShown) { FormatControls(controller: controller).padding(16).frame(width: 380) }
        Button { controller.toggleList(.checklist) } label: { Image("ic_note_checklist") }
            .accessibilityLabel("Checklist")
            .accessibilityIdentifier("note.bar.checklist")
        Button { controller.insertBlock(NoteLines.newTable()) } label: { Image("ic_note_table") }
            .accessibilityLabel("Table")
            .accessibilityIdentifier("note.bar.table")
        Menu { AttachMenu(attach: $attach) } label: { Image("ic_note_attach") }
            .accessibilityLabel("Attach")
            .accessibilityIdentifier("note.bar.attach")
        Button { NoteDrawings.new(controller) } label: { Image("ic_note_draw") }
            .accessibilityLabel("Drawing")
            .accessibilityIdentifier("note.bar.draw")
    }
}
#endif

/// Attach's sources: the photo library, the camera, the document scanner
/// and files; each lands beside the page and goes in at the caret (a
/// picture as a picture, anything else as a file).
struct NoteAttachments: ViewModifier {
    @Binding var kind: NoteAttachKind?
    @Binding var photos: [PhotosPickerItem]
    let controller: NoteEditorController
    let notes: NotesModel

    func body(content: Content) -> some View {
        content
            .photosPicker(isPresented: shown(.photos), selection: $photos, maxSelectionCount: 10, matching: .images)
            .onChange(of: photos) {
                let items = photos
                photos = []
                Task { await addPhotos(items) }
            }
            .fileImporter(isPresented: shown(.file), allowedContentTypes: [.item], allowsMultipleSelection: true) { result in
                guard case .success(let urls) = result else { return }
                Task { await send(urls.compactMap(keepFile)) }
            }
            #if os(iOS)
            .fullScreenCover(isPresented: shown(.camera)) {
                CameraPicker { url in
                    guard let url else { return unread() }
                    Task { await send([keep(url)].compactMap(\.self)) }
                }
                .ignoresSafeArea()
            }
            .fullScreenCover(isPresented: shown(.scan)) {
                DocumentCamera { pages in Task { await addScan(pages) } }.ignoresSafeArea()
            }
            #endif
    }

    private func shown(_ k: NoteAttachKind) -> Binding<Bool> {
        Binding(get: { kind == k }, set: { if !$0, kind == k { kind = nil } })
    }

    /// The photos chosen, all kept before the first is sent: one still in
    /// iCloud is fetched by the system first.
    private func addPhotos(_ items: [PhotosPickerItem]) async {
        var kept: [Kept] = []
        for item in items {
            guard let data = try? await item.loadTransferable(type: Data.self) else {
                unread()
                continue
            }
            let ext = item.supportedContentTypes.first?.preferredFilenameExtension ?? "jpg"
            if let one = keep(staged("Photo \(Self.stamp.string(from: Date())).\(ext)", data)) { kept.append(one) }
        }
        await send(kept)
    }

    private func keepFile(_ url: URL) -> Kept? {
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        guard let data = try? Data(contentsOf: url) else {
            unread()
            return nil
        }
        return keep(staged(url.lastPathComponent, data))
    }

    private func unread() { notes.failed("Could not read this file. Choose it again.") }

    /// A scan's pages as one PDF (the core's), put in as a file.
    private func addScan(_ pages: [URL]) async {
        defer { if let dir = pages.first?.deletingLastPathComponent() { try? FileManager.default.removeItem(at: dir) } }
        guard let url = staged(ScanNames.fileName(ScanNames.defaultName(), pdf: true), Data()),
              (try? ScanFiles.pdf(pages, to: url)) != nil else { return unread() }
        await send([keep(url)].compactMap(\.self))
    }

    /// A file the core keeps for the page.
    private struct Kept {
        let number: Int64
        let name: String
        let image: Bool
    }

    /// Hands a file to the core, which keeps a copy until it is stored
    /// beside the page.
    private func keep(_ url: URL?) -> Kept? {
        guard let url else {
            unread()
            return nil
        }
        do {
            let name = url.lastPathComponent
            let image = UTType(filenameExtension: url.pathExtension)?.conforms(to: .image) ?? false
            let number = try controller.session.keepFile(local: url.path, name: name, picture: image)
            return Kept(number: number, name: name, image: image)
        } catch {
            notes.failed(CoreErrors.message(error))
            return nil
        }
    }

    /// Kept files stored beside the page and put in at the caret, one
    /// after another. The system lets it go on for a while with the app
    /// left; what it does not get to is sent later by the core.
    private func send(_ kept: [Kept]) async {
        #if os(iOS)
        let time = BackgroundTime("note files")
        defer { time.end() }
        #endif
        for file in kept {
            do {
                guard let src = try await controller.session.addFile(file.number) else {
                    if !controller.session.isLeft { notes.failed("Added when connected") }
                    continue
                }
                controller.insertBlock(file.image ? .make(.image, src: src) : .make(.attachment, src: src, name: file.name))
            } catch {
                notes.failed(CoreErrors.message(error))
            }
        }
    }

    /// A photo's name's time, as the camera's photos are named.
    @MainActor private static let stamp: DateFormatter = {
        let f = DateFormatter()
        f.dateFormat = "yyyy-MM-dd HH.mm.ss"
        return f
    }()

    /// Bytes written to a file of their own for the core to take in.
    private func staged(_ name: String, _ data: Data) -> URL? {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
        let url = dir.appendingPathComponent(name)
        do {
            try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            try data.write(to: url)
            return url
        } catch {
            return nil
        }
    }
}
