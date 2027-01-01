// One open PDF on the PDF screen, as the web's PDF editor works it
// (web/src/screens/pdf): read it, annotate it, fill its form, sign it.
//
// Every change to the file is the core's engine (the core's PdfDocument:
// the same steps Hearth's server runs for the web, so the bytes match),
// made on the document in memory; the pages are drawn by PDFKit from a
// copy the core writes after each change (`shown`), so what is drawn is
// what will be saved. Nothing reaches the file until `save()` (the screen
// calls it when it closes and when the app leaves the front): the core's
// copy is written, then sent with the core's conditional upload
// (saveEdit), which replaces only the version the edits started from, so
// a change made elsewhere meanwhile is a conflict for the person to
// settle in Transfers, never overwritten.

import Foundation
import HearthCore
import Observation

/// What a press on the page does.
public enum PdfTool: String, CaseIterable, Sendable {
    case read, pen, highlighter, text, tick, cross, dot, rectangle, oval, line, arrow, eraser, fill

    /// Marks for a printed box, drawn by the same core on every device.
    public var mark: PdfFormMark? {
        switch self {
        case .tick: .tick
        case .cross: .cross
        case .dot: .dot
        default: nil
        }
    }
}

/// The few colours the annotate bar offers (the web's defaults among them).
public enum PdfInk: String, CaseIterable, Sendable {
    case black, red, blue, green, yellow

    /// Red, green, blue, 0...255.
    public var rgb: (UInt8, UInt8, UInt8) {
        switch self {
        case .black: (0x1b, 0x1b, 0x1b)
        case .red: (0xe3, 0x22, 0x22)
        case .blue: (0x1e, 0x6f, 0xd9)
        case .green: (0x2e, 0x9e, 0x5c)
        case .yellow: (0xff, 0xd4, 0x00)
        }
    }
}

/// The document's calls, one at a time and off the main actor.
actor PdfWorker {
    let doc: PdfDocument

    init(_ doc: PdfDocument) { self.doc = doc }

    // saveTo marks the copy clean before queuing can fail. Retry the
    // same bytes without writing another revision of a signed PDF.
    private var needsUpload = false

    func save(local: String, path: String, core: any HearthProtocol) throws -> Int64? {
        if doc.isModified() {
            _ = try doc.saveTo(path: local)
            needsUpload = true
        }
        guard needsUpload else { return nil }
        let upload = try core.saveEdit(path: path, local: local)
        needsUpload = false
        return upload
    }

    func run<T: Sendable>(_ body: @Sendable (PdfDocument) throws -> T) throws -> T { try body(doc) }
}

@MainActor
@Observable
public final class PdfModel: Identifiable {
    /// Where the screen stands.
    public enum Phase: Equatable, Sendable {
        case opening
        /// The file asks for a password (again, when `wrong`).
        case password(wrong: Bool)
        case ready
        /// It cannot be opened, in these words.
        case failed(String)
    }

    public nonisolated let id = UUID()
    public let entry: FileEntry
    public private(set) var phase: Phase = .opening
    /// Every page's size as shown, in points (the core's).
    public private(set) var sizes: [PdfPageSize] = []
    /// The file the pages are drawn from, and its version: bumped after
    /// every change so the pages are drawn again.
    public private(set) var shown: URL?
    public private(set) var version = 0
    public private(set) var outline: [PdfOutlineEntry] = []
    public private(set) var fields: [PdfFormField] = []
    public private(set) var canUndo = false
    public private(set) var canRedo = false
    /// The file may be changed: the person may edit it on Hearth, and it
    /// is no XFA form.
    public private(set) var mayEdit = false
    /// Opened from the Library to read (Maintainer, 2026-12-07: as the web's
    /// Library opens its reader): the editing tools wait behind Edit, and
    /// the place is Hearth's reading place, kept as one reads.
    public var reading = false
    /// Edit was chosen on a PDF opened to read: its tools are offered.
    public var editing = false
    /// Whether the editing tools are offered: the file may change, and it
    /// was not opened to read or Edit was chosen.
    public var editable: Bool { mayEdit && (!reading || editing) }
    /// A signed PDF whose change waits for the person's agreement.
    public private(set) var askSignatures = false
    public private(set) var closing = false
    @ObservationIgnored private var editCount = 0
    /// A short line to show (a refusal, a failure); cleared when shown.
    public var notice: String?
    /// The form needs its scripts: it is filled on the web (the screen
    /// offers Hearth's PDF page); cleared when answered.
    public var needsWeb = false
    /// The tool in hand.
    public private(set) var tool: PdfTool = .read
    /// The colour of the pen, shapes and text boxes, and the highlighter's.
    public var ink: PdfInk = .black
    public var marker: PdfInk = .yellow
    /// The search: its words, its hits as found, whether it runs.
    public private(set) var query = ""
    public private(set) var hits: [PdfHit] = []
    public private(set) var searching = false
    /// The hit shown on the page.
    public var hit: PdfHit?
    /// The form field being filled (its place in `fieldOrder`).
    public private(set) var field: Int?
    /// Keep a draft with the document so saving never depends on focus
    /// notifications arriving before the field leaves the screen.
    public private(set) var fieldText = ""
    @ObservationIgnored private var originalText = ""

    @ObservationIgnored public let core: any HearthProtocol
    /// When it was asked for, and where its first page's time goes (the
    /// app's; none in tests).
    @ObservationIgnored public var opened: ContinuousClock.Instant?
    /// When the device's copy was ready, the core's document open, and the
    /// screen told to show the pages (the first page's parts).
    @ObservationIgnored private var copied: ContinuousClock.Instant?
    @ObservationIgnored private var parsed: ContinuousClock.Instant?
    @ObservationIgnored private var readied: ContinuousClock.Instant?
    @ObservationIgnored public var budgets: Budgets?
    @ObservationIgnored private let cacheDir: URL
    @ObservationIgnored private var worker: PdfWorker?
    @ObservationIgnored private var local: String?
    /// A background save may still be queued when the person signs.
    @ObservationIgnored private var lastUpload: Int64?
    @ObservationIgnored private var password: String?
    @ObservationIgnored private var searchTask: Task<Void, Never>?
    @ObservationIgnored private var searchStop: SearchStop?
    @ObservationIgnored private var pendingSigned: (@Sendable (PdfDocument) throws -> Void)?
    /// The edits launched and not finished, in order.
    @ObservationIgnored private var edits: Task<Void, Never>?

    /// The pen's width and the shapes', in points (the web's pdf.js ink
    /// default is 1; a finger's line reads better a little wider).
    public nonisolated static let penWidth = 2.0
    public nonisolated static let shapeWidth = 2.0
    /// How far from a comment the eraser still takes it, in points.
    public nonisolated static let eraserReach = 6.0
    /// A text box's width and its line height, in points (12 pt text).
    public nonisolated static let textBoxWidth = 180.0
    public nonisolated static let textLine = 16.0

    /// `cacheDir`: where the shown copy is written.
    public init(core: any HearthProtocol, entry: FileEntry, cacheDir: URL) {
        self.core = core
        self.entry = entry
        self.cacheDir = cacheDir
    }

    /// The account's username: who comments are by, as on the web.
    private var author: String { core.account()?.username ?? "" }

    // MARK: Opening

    /// Opens the file: its copy on the device (fetched when there is no
    /// current one), then the document.
    public func open(password: String? = nil) async {
        self.password = password
        phase = .opening
        do {
            let copy: String
            if let local { copy = local } else { copy = try await core.openFile(path: entry.path).local }
            local = copy
            copied = .now
            let doc = try await Task.detached { try PdfDocument.open(path: copy, password: password) }.value
            parsed = .now
            await show(doc, URL(fileURLWithPath: copy))
        } catch PdfError.NeedsPassword {
            phase = .password(wrong: false)
        } catch PdfError.WrongPassword {
            phase = .password(wrong: true)
        } catch {
            phase = .failed(Self.words(error))
        }
    }

    /// The document opened: its pages laid out, drawn from `file`. The
    /// pages show first; the outline, the form and the history follow
    /// (none is needed to see the first page).
    private func show(_ doc: PdfDocument, _ file: URL) async {
        let w = PdfWorker(doc)
        sizes = (try? await w.run { $0.pageSizes() }) ?? []
        worker = w
        shown = file
        version += 1
        phase = .ready
        readied = .now
        let (o, f, xfa) = (try? await w.run { d in (d.outline(), d.formFields(), d.isXfa()) }) ?? ([], [], true)
        outline = o
        fields = f
        mayEdit = entry.mayChange && !xfa
        await refreshHistory()
    }

    // MARK: Annotating

    /// Freehand strokes with the pen (view-space points of one page).
    public func ink(page: Int, strokes: [[PdfPoint]]) {
        let style = style(ink, width: Self.penWidth), author = author
        edit { _ = try $0.addInk(page: UInt32(page), strokes: strokes, style: style, contents: "", author: author) }
    }

    /// A highlight of the glyphs `range` on `page` (the highlighter).
    public func highlight(page: Int, range: PdfGlyphRange) {
        let style = style(marker), author = author
        edit { d in
            let quads = try d.selectionQuads(page: UInt32(page), glyphs: range)
            if !quads.isEmpty { _ = try d.addMarkup(page: UInt32(page), kind: .highlight, quads: quads, style: style, contents: "", author: author) }
        }
    }

    /// A shape drawn with one of the shape tools.
    public func shape(page: Int, _ shape: PdfShape) {
        let style = style(ink, width: Self.shapeWidth), author = author
        edit { _ = try $0.addShape(page: UInt32(page), shape: shape, style: style, contents: "", author: author) }
    }

    /// A printed box, or a checkbox with a real value.
    public func markBox(page: Int, at: PdfPoint, mark: PdfFormMark) {
        let author = author
        edit { try $0.markBox(page: UInt32(page), at: at, mark: mark, author: author) }
    }

    /// A text box with `text` whose top left is at `at`.
    public func textBox(page: Int, at: PdfPoint, text: String) {
        let lines = Double(text.split(separator: "\n", omittingEmptySubsequences: false).count)
        let rect = PdfRect(x0: at.x, y0: at.y, x1: at.x + Self.textBoxWidth, y1: at.y + lines * Self.textLine + 8)
        let style = style(ink), author = author
        edit { _ = try $0.addTextBox(page: UInt32(page), rect: rect, text: text, fontSize: nil, style: style, author: author) }
    }

    /// The eraser at `at`: the comment under it goes.
    public func erase(page: Int, at: PdfPoint) {
        edit { d in
            if let c = d.commentAt(page: UInt32(page), at: at, reach: Self.eraserReach) {
                try d.deleteComment(page: c.page, index: c.index)
            }
        }
    }

    public func undo() { edit { _ = $0.undo() } }
    public func redo() { edit { _ = $0.redo() } }

    // MARK: Text

    /// The glyph at `at` on `page`, to start or stretch a selection.
    public func glyphAt(page: Int, at: PdfPoint) async -> UInt32? {
        guard let worker else { return nil }
        return (try? await worker.run { try $0.glyphAt(page: UInt32(page), at: at) }) ?? nil
    }

    /// The quads of glyphs `range` on `page` (a selection's look).
    public func quads(page: Int, range: PdfGlyphRange) async -> [PdfQuad] {
        guard let worker else { return [] }
        return (try? await worker.run { try $0.selectionQuads(page: UInt32(page), glyphs: range) }) ?? []
    }

    /// A page's text with each glyph's box (for a reader's own use: what
    /// is on screen, where a passage is).
    public func text(page: Int) async -> PdfPageText? {
        guard let worker else { return nil }
        return try? await worker.run { try $0.pageText(page: UInt32(page)) }
    }

    /// Searches every page; hits arrive in page order as they are found.
    public func search(_ words: String) {
        query = words
        searchStop?.stop()
        searchTask?.cancel()
        hits = []
        hit = nil
        guard let worker, !words.trimmingCharacters(in: .whitespaces).isEmpty else {
            searching = false
            return
        }
        let stop = SearchStop()
        searchStop = stop
        searching = true
        let sink = HitSink(stop: stop) { [weak self] h in
            Task { @MainActor in if !stop.stopped { self?.hits.append(h) } }
        }
        searchTask = Task {
            _ = try? await worker.run { $0.search(query: words, options: PdfSearchOptions(caseSensitive: false, wholeWords: false), sink: sink) }
            // The hits' last appends are queued behind this.
            await Task.yield()
            if !stop.stopped { searching = false }
        }
    }

    // MARK: Forms

    /// The fields a person fills, in the form's tab order: those with a
    /// place on a page, neither buttons nor signatures nor read only.
    public var fieldOrder: [PdfFormField] {
        fields.filter { !$0.widgets.isEmpty && !$0.readOnly && $0.kind != .pushButton && $0.kind != .signature }
    }

    /// Changing tools ends a field before its bar disappears.
    public func useTool(_ next: PdfTool) {
        if next != .fill { goToField(nil) }
        tool = next
    }

    /// Starts filling at the field `index` of `fieldOrder` (nil: ends).
    public func goToField(_ index: Int?) {
        let order = fieldOrder
        let next = index.flatMap { order.indices.contains($0) ? $0 : nil }
        guard next != field else { return }
        commitFieldText()
        field = next
        tool = next == nil ? .read : .fill
        originalText = next.flatMap { order[$0].value.first } ?? ""
        fieldText = originalText
    }

    /// The native text control owns selection and deletion. Keep its value
    /// until the draft is committed, even when the last character goes.
    public func editFieldText(_ value: String) {
        guard let field, fieldOrder.indices.contains(field) else { return }
        let f = fieldOrder[field]
        guard f.kind == .text else { return }
        fieldText = f.maxLen.map { String(value.prefix(Int($0))) } ?? value
    }

    /// One undo step on leaving the field or saving, including an empty value.
    private func commitFieldText() {
        guard fieldText != originalText, let field, fieldOrder.indices.contains(field) else { return }
        let f = fieldOrder[field]
        guard f.kind == .text else { return }
        fill(f.name, .text(text: fieldText))
        originalText = fieldText
    }

    /// The field whose widget is at `at` on `page`, to fill it.
    public func fieldAt(page: Int, at: PdfPoint) -> Int? {
        fieldOrder.firstIndex { f in
            f.widgets.contains { w in
                Int(w.page) == page && (w.rect.x0...w.rect.x1).contains(at.x) && (w.rect.y0...w.rect.y1).contains(at.y)
            }
        }
    }

    /// Fills the field `name` with `input` (one undoable step).
    public func fill(_ name: String, _ input: PdfFieldInput) {
        edit { try $0.fill(values: [PdfFieldValue(name: name, input: input)]) }
    }

    // MARK: Saving and signing

    /// Waits for the edits already queued, including the last field.
    public func settle() async {
        await edits?.value
    }

    /// Writes the edits into the core's copy and queues the conditional
    /// upload (the transfers send it). Answers the upload's transfer id
    /// (nil: nothing to save).
    @discardableResult
    public func save() async -> Int64? {
        do {
            return try await saveEdits()
        } catch {
            notice = Self.words(error)
            return nil
        }
    }

    /// Keep the field and the sheet in place until the last edit and
    /// any consent question are settled and the copy has been queued.
    enum Close: Equatable {
        case saved, stay, failed(String)
    }

    /// An unchanged file succeeds. Earlier notices have no bearing on
    /// the result of this particular save.
    func saveForClose() async -> Close {
        guard !closing else { return .stay }
        closing = true
        defer { closing = false }
        commitFieldText()
        let atStart = editCount
        do {
            _ = try await saveEdits()
        } catch {
            return .failed(Self.words(error))
        }
        guard !askSignatures, !needsWeb, atStart == editCount, fieldText == originalText else { return .stay }
        return .saved
    }

    /// Signing needs to tell a failed save apart from an unchanged file.
    private func saveEdits() async throws -> Int64? {
        commitFieldText()
        await settle()
        guard let worker, let local else { return nil }
        let id = try await worker.save(local: local, path: entry.path, core: core)
        if let id { lastUpload = id }
        await refreshHistory()
        return id
    }

    /// The form's empty signature field a tap at `at` on `page` means
    /// (under it or a fingertip away), or nil: there the signature goes
    /// into the field, as the web's Fill & Sign puts it.
    public func signatureField(page: Int, near at: PdfPoint) async -> PdfSignatureField? {
        guard let worker else { return nil }
        return try? await worker.run { $0.signatureFieldNear(page: UInt32(page), at: at) }
    }

    /// The form's first empty signature field (where Sign starts), or nil.
    public func firstSignatureField() async -> PdfSignatureField? {
        guard let worker else { return nil }
        return try? await worker.run { $0.signatureFields().first }
    }

    /// Why the PDF's own security settings refuse signing with `with` in
    /// a signature field (`inField`) or elsewhere on a page, in the words
    /// to show; nil when allowed. Asked before any work, so a locked
    /// form's refusal is said when the person taps, not after the edits
    /// were sent.
    public func signRefusal(inField: Bool, with: SignWith) async -> String? {
        guard let worker else { return nil }
        return try? await worker.run { $0.signRefusal(inField: inField, with: with) }
    }

    /// Signs the file with the saved signature `signature`: into the
    /// form's signature field `place.field` (the picture alone, Hearth's
    /// sign_field), or at `place` with `with`'s certificate or as a
    /// picture drawn there. What the PDF's settings refuse is said first,
    /// and nothing is sent; else the edits go first, then Hearth signs,
    /// then the signed file is shown. Answers the level reached, or nil.
    /// `nameDate` off leaves the name and date off a certificate
    /// signature's box (the picture alone; the certificate and time stay
    /// in the signature).
    public func sign(at place: SignPlace, signature: Int64, with: SignWith, nameDate: Bool = true) async -> String? {
        if let refusal = await signRefusal(inField: place.field != nil, with: with) {
            notice = refusal
            return nil
        }
        useTool(.read)
        do {
            let upload = try await saveEdits() ?? lastUpload
            guard !askSignatures, !needsWeb else { return nil }
            let signed = try await core.signPdf(path: entry.path, upload: upload, place: place, signature: signature, with: with, reason: "", nameDate: nameDate)
            lastUpload = nil
            local = signed.local
            let password = password
            let doc = try await Task.detached { try PdfDocument.open(path: signed.local, password: password) }.value
            await show(doc, URL(fileURLWithPath: signed.local))
            return signed.level
        } catch {
            notice = Self.words(error)
            return nil
        }
    }

    /// The person agreed that changing this signed PDF may make its
    /// signatures invalid (as the web asks); the edit is tried again.
    public func agreeSignaturesMayBreak() {
        askSignatures = false
        guard let retry = pendingSigned else { return }
        pendingSigned = nil
        // Track the retry immediately so even a prompt Close waits for it.
        edit { d in
            d.agreeSignaturesMayBreak()
            try retry(d)
        }
    }

    public func declineSignatures() {
        askSignatures = false
        if pendingSigned != nil, fieldText == originalText, let field, fieldOrder.indices.contains(field) {
            originalText = fieldOrder[field].value.first ?? ""
            fieldText = originalText
        }
        pendingSigned = nil
    }

    /// The first page reached the screen (the view tells): measured once
    /// from `opened`.
    public func firstPageShown() {
        guard let opened else { return }
        self.opened = nil
        let part = { (at: ContinuousClock.Instant?) in at.map { $0 - opened } }
        budgets?.pdfFirstPageShown(in: ContinuousClock.now - opened,
                                   copy: part(copied), doc: part(parsed), ready: part(readied))
    }

    /// Stops the search and lets the document go (after `save()`).
    public func close() {
        searchStop?.stop()
        searchTask?.cancel()
        worker = nil
    }

    // MARK: The one way a change is made

    /// Runs `change` on the document after the edits before it, then
    /// writes the shown copy and has the pages drawn again. A signed PDF
    /// asks first; a refusal is shown.
    private func edit(_ change: @escaping @Sendable (PdfDocument) throws -> Void) {
        guard let worker else { return }
        editCount += 1
        let before = edits
        let shownFile = shownURL
        edits = Task {
            await before?.value
            do {
                let f = try await worker.run { d in
                    try change(d)
                    try d.writeShown(path: shownFile.path)
                    return d.formFields()
                }
                shown = shownFile
                version += 1
                fields = f
            } catch PdfError.Signed {
                pendingSigned = change
                askSignatures = true
            } catch PdfError.NeedsScripts {
                needsWeb = true
            } catch {
                // Keep the screen for a refused edit even when saving
                // the other edits succeeded.
                editCount += 1
                notice = Self.words(error)
            }
            await refreshHistory()
        }
    }

    private func refreshHistory() async {
        guard let worker else { return }
        if let history = try? await worker.run({ d in (d.canUndo(), d.canRedo()) }) {
            canUndo = history.0
            canRedo = history.1
        }
    }

    /// The copy the pages are drawn from while there are unsaved edits.
    private var shownURL: URL {
        let dir = cacheDir.appendingPathComponent("pdf-shown", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir.appendingPathComponent("\(entry.id).pdf")
    }

    private func style(_ c: PdfInk, width: Double? = nil) -> PdfCommentStyle {
        let (r, g, b) = c.rgb
        return PdfCommentStyle(color: PdfColor(red: r, green: g, blue: b), opacity: nil, width: width)
    }

    /// A refusal or failure as the screen says it.
    public static func words(_ error: any Error) -> String {
        guard let e = error as? PdfError else { return CoreErrors.message(error) }
        switch e {
        case .NotPermitted(let what): return "The document does not allow \(what)"
        case .XfaForm: return "This form cannot be changed here"
        case .NeedsScripts: return "This form runs scripts"
        case .Signed: return "The document is signed"
        case .Unreadable: return "This PDF cannot be opened"
        case .BadValue(_, let reason): return reason
        default: return String(describing: e)
        }
    }
}

/// A search's stop flag, read by the core's thread.
final class SearchStop: @unchecked Sendable {
    private let lock = NSLock()
    private var value = false
    var stopped: Bool { lock.withLock { value } }
    func stop() { lock.withLock { value = true } }
}

/// Hands the core's hits to the model as they are found.
final class HitSink: PdfSearchSink, @unchecked Sendable {
    let stop: SearchStop
    let found: @Sendable (PdfHit) -> Void

    init(stop: SearchStop, found: @escaping @Sendable (PdfHit) -> Void) {
        self.stop = stop
        self.found = found
    }

    func hit(hit: PdfHit) -> Bool {
        if stop.stopped { return false }
        found(hit)
        return true
    }

    func pageDone(page: UInt32) -> Bool { !stop.stopped }
}
