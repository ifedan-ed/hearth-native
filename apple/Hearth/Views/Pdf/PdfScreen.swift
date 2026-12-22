// The PDF screen: the pages (PdfReaderView, drawn by PDFKit), and the web
// PDF editor's work on them, natively: search with hits listed as found,
// the pages and the contents, a page number to go to, the annotate bar
// (pen, highlighter, text, shapes, eraser, undo and redo), filling the
// form field by field, and signing. Every change is the core's
// (PdfModel); the screen saves through the core when it closes and when
// the app leaves the front.

import HearthCore
import HearthKit
import SwiftUI

/// What the screen's foot shows.
private enum PdfFoot { case none, annotate, search, sign }

/// A sheet over the screen.
private enum PdfSheet: String, Identifiable {
    case pages, outline, signature
    var id: String { rawValue }
}

struct PdfScreen: View {
    let model: PdfModel
    @Environment(AppModel.self) private var app
    @Environment(\.scenePhase) private var phase
    @State private var screenID = UUID()
    @State private var reader = PdfReader()
    @State private var foot = PdfFoot.none
    @State private var sheet: PdfSheet?
    @State private var jumpAsked = false
    @State private var jumpText = ""
    @State private var textAt: (page: Int, at: PdfPoint)?
    @State private var textBoxText = ""
    @State private var password = ""
    @State private var sign = PdfSignState()

    private var editorPrompts: some View {
        readerScreen
        .disabled(model.closing || sign.busy)
        .interactiveDismissDisabled()
        .accessibilityIdentifier("pdf.screen")
        .sheet(item: $sheet) { s in sheetView(s) }
        .alert("Go to page", isPresented: $jumpAsked) {
            TextField("1–\(model.sizes.count)", text: $jumpText)
                #if os(iOS)
                .keyboardType(.numberPad)
                #endif
                .accessibilityIdentifier("pdf.jump.field")
            Button("Go") {
                if let n = Int(jumpText), (1...model.sizes.count).contains(n) { reader.go(to: n - 1) }
                jumpText = ""
            }
            .accessibilityIdentifier("pdf.jump.go")
            Button("Cancel", role: .cancel) { jumpText = "" }
        }
        .alert("Text", isPresented: textAsked, presenting: textAt) { place in
            TextField("", text: $textBoxText).accessibilityIdentifier("pdf.textbox.field")
            Button("Done") {
                let t = textBoxText.trimmingCharacters(in: .whitespacesAndNewlines)
                if !t.isEmpty { model.textBox(page: place.page, at: place.at, text: t) }
                textAt = nil
                textBoxText = ""
            }
            .accessibilityIdentifier("pdf.textbox.place")
            Button("Cancel", role: .cancel) { textAt = nil; textBoxText = "" }
        }
    }

    private var documentPrompts: some View {
        editorPrompts
        .alert("Password", isPresented: passwordAsked) {
            SecureField("Password", text: $password).accessibilityIdentifier("pdf.password")
            Button("Open") { Task { await model.open(password: password) } }
            Button("Cancel", role: .cancel) { app.closePdf() }
        } message: {
            if case .password(true) = model.phase { Text("Wrong password") }
        }
        .alert("This PDF is signed", isPresented: signaturesAsked) {
            Button("Change it") { model.agreeSignaturesMayBreak() }
                .accessibilityIdentifier("pdf.signed.change")
            Button("Cancel", role: .cancel) { model.declineSignatures() }
        }
        .alert("This form runs scripts", isPresented: needsWebShown) {
            Button("Open on the web") {
                let path = "/pdf/\(model.entry.id)", name = model.entry.name
                model.needsWeb = false
                app.closePdf { [weak app] in
                    Task { await app?.openWeb(path, title: name) }
                }
            }
            .accessibilityIdentifier("pdf.open.web")
            Button("Cancel", role: .cancel) { model.needsWeb = false }
        }
        .alert(model.notice ?? "", isPresented: noticeShown) {
            Button("OK") { model.notice = nil }
        }
    }

    /// A link asks for the screen, and nothing half made would be lost:
    /// words being typed for a text box, or a signature being drawn or
    /// signed with, are finished first.
    private var leaving: Bool {
        app.leaveAsked && !model.closing && !sign.busy && textAt == nil && sheet != .signature
    }

    private var closePrompt: some View {
        // Only a button carrying this specific failure may clear it.
        documentPrompts.alert("Could not save this PDF", isPresented: Binding(
            get: { app.pdfCloseFailure != nil }, set: { _ in }
        ), presenting: app.pdfCloseFailure) { failure in
            Button("Retry") { app.answerPdfClose(.retry, for: failure) }
                .accessibilityIdentifier("pdf.close.retry")
            Button("Discard", role: .destructive) { app.answerPdfClose(.discard, for: failure) }
                .accessibilityIdentifier("pdf.close.discard")
            Button("Cancel", role: .cancel) { app.answerPdfClose(.cancel, for: failure) }
                .accessibilityIdentifier("pdf.close.cancel")
        } message: { failure in
            Text("\(failure.words)\n\nDiscard closes the PDF. You may lose changes that have not reached Hearth.")
        }
    }

    var body: some View {
        closePrompt
        // A link waiting closes this as Close does.
        .onChange(of: leaving, initial: true) {
            guard leaving else { return }
            app.leaveTaken()
            app.closePdf()
        }
        .onChange(of: phase) {
            if phase == .background {
                Task { _ = await model.save() }
            }
        }
        .onChange(of: model.hit) { reader.marks = marks }
        .onChange(of: model.hits.count) { reader.marks = marks }
        .onChange(of: model.field) {
            reader.marks = marks
            if let f = model.field, let w = model.fieldOrder[f].widgets.first {
                reader.go(to: Int(w.page), top: max(0, w.rect.y0 - 80))
            }
        }
        .onChange(of: sign.place) { reader.marks = marks }
        .task(id: foot) {
            guard foot == .sign else { return }
            let certificates = try? await model.core.signCertificates()
            guard !Task.isCancelled else { return }
            sign.certificates = certificates
            sign.with = certificates?.preferred ?? .picture
            await placeFirst()
        }
        .onAppear {
            app.screenOver(screenID, active: true)
            reader.onFirstPage = { [model, reader, app] in
                model.firstPageShown()
                Task { await PdfBudget.turnIfAsked(reader, budgets: app.budgets) }
                if model.reading { Task { await PdfReadingPlace.restore(model: model, reader: reader, core: app.core) } }
            }
        }
        // Opened to read: the page in view is Hearth's reading place (the
        // web's reader continues there, and the other way round).
        .onChange(of: reader.visiblePage) {
            if model.reading { PdfReadingPlace.save(model: model, page: reader.visiblePage, core: app.core) }
        }
        .onDisappear {
            app.screenOver(screenID, active: false)
            if model.reading { Task { [core = app.core] in try? await core.readerSendPlaces() } }
        }
    }

    @ViewBuilder private var content: some View {
        switch model.phase {
        case .opening, .password:
            ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
        case .failed(let words):
            ContentUnavailableView {
                Label { Text(words) } icon: { HearthIcon(name: "ic_file_pdf", size: 48) }
            }
        case .ready:
            ZStack(alignment: .bottomLeading) {
                PdfReaderView(url: model.shown, version: model.version, reader: reader, onTap: tap)
                    .ignoresSafeArea(.container, edges: .bottom)
                PdfToolLayer(model: model, reader: reader)
                #if os(iOS)
                pageChip.padding(12)
                #endif
                if reader.canGoBack { backChip }
            }
        }
    }

    /// A press on a page: by the tool in hand (or the signature's place).
    private func tap(_ page: Int, _ at: PdfPoint) {
        if foot == .sign {
            guard model.sizes.indices.contains(page) else { return }
            Task { await placeSignature(page: page, at: at) }
            return
        }
        switch model.tool {
        case .read, .fill:
            if let f = model.fieldAt(page: page, at: at), model.editable {
                if foot == .search { selectFoot(.none) }
                model.goToField(f)
            }
        case .text:
            textAt = (page, at)
        case .tick, .cross, .dot:
            if let mark = model.tool.mark { model.markBox(page: page, at: at, mark: mark) }
        case .eraser:
            model.erase(page: page, at: at)
        default: break
        }
    }

    /// Back to where a link or a Contents entry moved from, over the
    /// pages' top left.
    private var backChip: some View {
        VStack {
            Button { reader.back() } label: {
                Label { Text("Back") } icon: { Image("ic_chevron_left") }
                    .font(.callout)
                    .padding(.horizontal, 12)
                    .frame(minHeight: 44)
                    .background(.thinMaterial, in: Capsule())
            }
            .buttonStyle(.plain)
            .padding(12)
            .accessibilityIdentifier("pdf.back")
            Spacer()
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    /// The page in view, "3 of 12"; a tap asks for a page to go to.
    private var pageChip: some View {
        Button { jumpAsked = true } label: {
            Text("\(reader.visiblePage + 1) of \(model.sizes.count)")
                .font(.callout.monospacedDigit())
                // At the largest sizes it would cover the page it names.
                .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                .padding(.horizontal, 12)
                .padding(.vertical, 6)
                .background(.thinMaterial, in: Capsule())
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier("pdf.page.chip")
    }

    // MARK: The bar

    /// On Mac a sheet puts cancellation and the first primary action
    /// into its bottom button row. Keep the whole toolbar in the sheet.
    @ViewBuilder private var readerScreen: some View {
        #if os(macOS)
        VStack(spacing: 0) {
            HStack(spacing: 12) {
                closeButton.keyboardShortcut(.cancelAction)
                Text(model.entry.name).font(.headline).lineLimit(1).truncationMode(.middle)
                Spacer(minLength: 0)
                if model.phase == .ready {
                    // PDFKit's Mac scroll view can claim a hit on a button
                    // drawn over it. Keep Go to page beside the other controls.
                    pageChip.fixedSize()
                    actions
                }
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 8)
            .background(.bar)
            Divider()
            content.frame(maxWidth: .infinity, maxHeight: .infinity)
            footer
        }
        .accessibilityElement(children: .contain)
        #else
        NavigationStack {
            content
                .navigationTitle(model.entry.name)
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) { closeButton }
                    if model.phase == .ready {
                        ToolbarItemGroup(placement: .primaryAction) { actions }
                    }
                }
                .safeAreaInset(edge: .bottom) { footer }
        }
        #endif
    }

    private var closeButton: some View {
        Button { app.closePdf() } label: { Image("ic_close") }
            .accessibilityLabel("Close")
            .accessibilityIdentifier("pdf.close")
    }

    /// Keep Contents on the toolbar whenever the PDF has an outline.
    @ViewBuilder private var actions: some View {
        if !model.outline.isEmpty {
            Button { sheet = .outline } label: { Image("ic_pdf_outline") }
                .accessibilityLabel("Contents")
                .accessibilityIdentifier("pdf.outline")
        }
        Button { selectFoot(foot == .search ? .none : .search) } label: { Image("ic_search") }
            .accessibilityLabel("Search")
            .accessibilityIdentifier("pdf.search")
        // Opened to read: the tools wait behind Edit.
        if model.mayEdit && !model.editable {
            Button("Edit") { model.editing = true }
                .accessibilityIdentifier("pdf.edit")
        }
        if model.editable {
            Button {
                selectFoot(foot == .annotate ? .none : .annotate)
            } label: { Image("ic_pen") }
                .accessibilityLabel("Annotate")
                .accessibilityIdentifier("pdf.annotate")
        }
        more
    }

    private var more: some View {
        Menu {
            // Read, as the web's PDF screen has it: the PDF joins the
            // Library (Hearth's reader opens it once) and is there next
            // time. Filled once it is in the Library; nothing more to do then.
            if let library = app.library {
                let held = library.holds(model.entry)
                Button { Task { await library.add(model.entry) } } label: {
                    Label { Text("Read") } icon: { Image(held ? "ic_app_library_on" : "ic_app_library") }
                }
                .disabled(held)
                .accessibilityIdentifier("pdf.menu.read")
            }
            Button { sheet = .pages } label: { Label { Text("Pages") } icon: { Image("ic_pdf_pages") } }
                .accessibilityIdentifier("pdf.menu.pages")
            Button { jumpAsked = true } label: { Label { Text("Go to page") } icon: { Image("ic_pdf_page_number") } }
                .accessibilityIdentifier("pdf.menu.jump")
            if model.editable && !model.fieldOrder.isEmpty {
                Button {
                    selectFoot(.none)
                    model.goToField(0)
                } label: { Label { Text("Fill in") } icon: { Image("ic_pdf_form") } }
                    .accessibilityIdentifier("pdf.menu.fill")
            }
            if model.editable {
                Button { selectFoot(.none); sheet = .signature } label: { Label { Text("Sign") } icon: { Image("ic_signature") } }
                    .accessibilityIdentifier("pdf.menu.sign")
            }
        } label: { Image("ic_more") }
            .accessibilityLabel("More")
            .accessibilityIdentifier("pdf.more")
    }

    // MARK: The foot

    /// Finish the previous bar's edits before switching. In particular,
    /// a field must not cover Sign or a drawing tool take placement taps.
    private func selectFoot(_ next: PdfFoot) {
        if foot == .search { model.search("") }
        if foot == .sign { sign.place = nil }
        model.useTool(next == .annotate ? .pen : .read)
        foot = next
    }

    @ViewBuilder private var footer: some View {
        if let f = model.field {
            PdfFormBar(model: model, index: f)
        } else {
            switch foot {
            case .annotate: PdfAnnotateBar(model: model) { selectFoot(.none) }
            case .search: PdfSearchPanel(model: model, reader: reader) { selectFoot(.none) }
            case .sign:
                PdfSignBar(state: sign, onSign: signNow, onCancel: { selectFoot(.none) })
            case .none: EmptyView()
            }
        }
    }

    /// A tap while signing: on or near one of the form's signature fields
    /// the signature goes into that field, elsewhere it is drawn on the
    /// page there; what the PDF's own settings refuse (a form locked
    /// against changes takes signatures in its fields only) is said now,
    /// and the place stays where it was.
    private func placeSignature(page: Int, at: PdfPoint) async {
        let field = await model.signatureField(page: page, near: at)
        if let refusal = await model.signRefusal(inField: field != nil, with: sign.with) {
            model.notice = refusal
            return
        }
        if let field {
            sign.placeIn(field)
        } else {
            let s = model.sizes[page]
            sign.placeAt(page: page, x: at.x, y: at.y, pageWidth: s.width, pageHeight: s.height)
        }
    }

    /// Where the signature starts once chosen: the form's first signature
    /// field (shown), else the middle of the page in view's lower part
    /// when the PDF may be drawn on; else nowhere until a tap.
    private func placeFirst() async {
        if let field = await model.firstSignatureField() {
            guard !Task.isCancelled, foot == .sign else { return }
            sign.placeIn(field)
            // The field low in view, the form above it.
            reader.go(to: Int(field.page), top: max(0, field.rect.y0 - 240))
            return
        }
        let page = reader.visiblePage
        guard model.sizes.indices.contains(page),
              await model.signRefusal(inField: false, with: sign.with) == nil,
              !Task.isCancelled, foot == .sign else { return }
        let s = model.sizes[page]
        sign.placeAt(page: page, x: s.width / 2, y: s.height * 0.75, pageWidth: s.width, pageHeight: s.height)
    }

    private func signNow() {
        guard let place = sign.place, let mark = sign.signature else { return }
        sign.busy = true
        Task {
            let level = await model.sign(at: place, signature: mark, with: sign.with, nameDate: sign.nameDate)
            sign.busy = false
            if let level {
                selectFoot(.none)
                model.notice = level == "picture" ? "Signed" : "Signed (\(level))"
            }
        }
    }

    // MARK: Sheets

    @ViewBuilder private func sheetView(_ s: PdfSheet) -> some View {
        switch s {
        case .pages:
            PdfPagesSheet(url: model.shown, version: model.version, count: model.sizes.count, current: reader.visiblePage) { p in
                sheet = nil
                reader.go(to: p)
            }
        case .outline:
            let tree = OutlineTree(model.outline)
            PdfOutlineSheet(tree: tree, current: tree.current(page: reader.visiblePage)) { i in
                sheet = nil
                let e = model.outline[i]
                if let p = e.page { reader.go(to: Int(p), top: e.top, remember: true) }
            }
        case .signature:
            PdfSignatureSheet(core: model.core) { id in
                sheet = nil
                sign.signature = id
                selectFoot(.sign)
            }
        }
    }

    // MARK: Marks and bindings

    /// What the reader marks: the search's hits (the current one), the
    /// field being filled, the signature's place.
    private var marks: [PdfMark] {
        var out: [PdfMark] = []
        if let h = model.hit {
            out.append(PdfMark(page: Int(h.page), rects: h.quads.map(\.box)))
        }
        if let f = model.field {
            for w in model.fieldOrder[f].widgets { out.append(PdfMark(page: Int(w.page), rects: [w.rect], look: .box)) }
        }
        if let p = sign.place {
            out.append(PdfMark(page: Int(p.page), rects: [PdfRect(x0: p.x, y0: p.y, x1: p.x + p.width, y1: p.y + p.height)], look: .box))
        }
        return out
    }

    private var textAsked: Binding<Bool> {
        Binding(get: { textAt != nil }, set: { if !$0 { textAt = nil } })
    }

    private var passwordAsked: Binding<Bool> {
        Binding(get: { if case .password = model.phase { true } else { false } }, set: { _ in })
    }

    private var signaturesAsked: Binding<Bool> {
        Binding(get: { model.askSignatures }, set: { if !$0 { model.declineSignatures() } })
    }

    private var needsWebShown: Binding<Bool> {
        Binding(get: { model.needsWeb }, set: { if !$0 { model.needsWeb = false } })
    }

    private var noticeShown: Binding<Bool> {
        Binding(get: { model.notice != nil }, set: { if !$0 { model.notice = nil } })
    }
}

extension PdfQuad {
    /// The box round the quad.
    var box: PdfRect {
        let xs = [topLeft.x, topRight.x, bottomLeft.x, bottomRight.x]
        let ys = [topLeft.y, topRight.y, bottomLeft.y, bottomRight.y]
        return PdfRect(x0: xs.min()!, y0: ys.min()!, x1: xs.max()!, y1: ys.max()!)
    }
}

/// A PDF opened to read keeps Hearth's reading place, the one the web's
/// reader (/reader/<id>) keeps: opened at it, and saved as the pages turn
/// (on the device at once, to Hearth when the screen closes).
@MainActor
enum PdfReadingPlace {
    /// Goes to Hearth's place for the file (the Library opened it, so
    /// Hearth knows it as read).
    static func restore(model: PdfModel, reader: PdfReader, core: any HearthProtocol) async {
        guard let book = try? await core.readerOpen(fileId: model.entry.id),
              case .pdf(let page, let at) = book.place, page >= 1, Int(page) <= model.sizes.count else { return }
        let height = model.sizes[Int(page) - 1].height
        reader.go(to: Int(page) - 1, top: at > 0 ? at * height : nil)
    }

    /// Saves `page` (from 0) as the place.
    static func save(model: PdfModel, page: Int, core: any HearthProtocol) {
        _ = try? core.readerSavePdfPlace(fileId: model.entry.id, page: Int64(page + 1), at: 0, pages: Int64(model.sizes.count))
    }
}
