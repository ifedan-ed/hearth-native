// An open page as the editor sees it: the lines it shows (kept in step
// with the core's page), the title, local edits sent as line splices,
// changes from elsewhere handed to the view, and the page's work behind
// it while it is shown (NoteEditor.run).

import Foundation
import HearthCore
import Observation

/// One open page. The view applies every change to its text and tells
/// the session; the session tells the core and keeps ``lines`` equal to
/// what the view shows (a correction from the core is applied to both).
@MainActor
@Observable
public final class NoteSession {
    /// The page's id (it changes once, when a page made on the device
    /// reaches Hearth).
    public private(set) var id: String
    /// The title (the editor's first line).
    public private(set) var title: String
    /// What heads the page in its title's place, for a page whose title
    /// nobody types (a diary's day, by its written date).
    public private(set) var heading: String?
    /// The page's first line as shown.
    public var firstLine: String { heading ?? title }
    /// The lines below the title, as the view shows them.
    @ObservationIgnored public private(set) var lines: [NoteLine]
    /// The person may edit the page.
    public let canEdit: Bool
    /// Undo and Redo have a step to take (the bar's buttons). The core
    /// keeps the person's own steps only, never others' changes.
    public private(set) var canUndo = false
    public private(set) var canRedo = false
    /// The page's tags: its own list, then those only in its text.
    public private(set) var tags: [String] = []
    /// Reads the tags once typing pauses.
    @ObservationIgnored private var readingTags: Task<Void, Never>?
    /// Changes from elsewhere, for the view to apply where it is (the
    /// caret kept). Set by the view.
    @ObservationIgnored public var applyRemote: (@MainActor ([NoteSplice]) -> Void)?
    /// The title changed from elsewhere.
    @ObservationIgnored public var titleChanged: (@MainActor (String) -> Void)?

    @ObservationIgnored let editor: any NoteEditorProtocol
    @ObservationIgnored let core: any HearthProtocol
    /// When the page was asked for, for the open budget; cleared once the
    /// first lines are drawn.
    @ObservationIgnored var opened: ContinuousClock.Instant?
    @ObservationIgnored var budgets: Budgets?
    /// When the keystroke being handled was asked for (the typing budget);
    /// cleared when its handling ends.
    @ObservationIgnored private var keyAsked: ContinuousClock.Instant?

    /// The page was left (``close()``): its work is not started again.
    @ObservationIgnored private var left = false
    /// The page was left.
    public var isLeft: Bool { left }

    init(editor: any NoteEditorProtocol, core: any HearthProtocol) {
        self.editor = editor
        self.core = core
        id = editor.id()
        title = editor.title()
        lines = editor.lines()
        canEdit = editor.canEdit()
        readTags()
    }

    /// The page's work while it is shown: run it in the view's task; it
    /// answers after ``close()``. The core's run ends before that only on
    /// a refusal (Hearth being out of reach never ends it); the page is
    /// still open and typed in, so its work is started again after
    /// `pause`, and once more after ``close()`` so what was typed
    /// meanwhile is sent. Without this, an ended run left the editor
    /// writing to memory alone.
    public func run(pause: Duration = .seconds(2)) async {
        while true {
            try? await editor.run()
            if left || Task.isCancelled { return }
            try? await Task.sleep(for: pause)
        }
    }

    /// The view drew the page's first lines: the open budget's end.
    public func shown() {
        guard let began = opened else { return }
        opened = nil
        budgets?.noteOpened(lines: lines.count, in: ContinuousClock.now - began)
    }

    /// A keystroke is asked of the view (its delegate's "should change"):
    /// the typing budget's start. A change the view makes on its own, with
    /// no key asked first, is not a keystroke and is not measured.
    public func keyBegan() {
        keyAsked = ContinuousClock.now
    }

    /// The view finished handling the change (its delegate's "did
    /// change"): the keystroke's whole handling is measured (the typing
    /// budget: a frame).
    public func keyHandled() {
        guard let began = keyAsked else { return }
        keyAsked = nil
        budgets?.noteTyped(in: ContinuousClock.now - began)
    }

    /// The view replaced `remove` lines at `at` with `insert`. Answers
    /// the core's correction for the view to apply too (a list's depth
    /// evened out), or nil.
    @discardableResult
    public func edit(at: Int, remove: Int, insert: [NoteLine]) -> NoteSplice? {
        guard at >= 0, remove >= 0, at + remove <= lines.count else { return nil }
        lines.replaceSubrange(at..<at + remove, with: insert)
        let fix = (try? editor.edit(at: UInt32(at), remove: UInt32(remove), insert: insert)).map { apply($0) }
        steps()
        readTagsSoon()
        return fix
    }

    /// Takes back the person's last step. Answers the change, for the view
    /// to write as it writes others' (changes from elsewhere not yet
    /// taken are handed to the view first).
    public func undo() -> NoteSplice? {
        step { try? self.editor.undo() }
    }

    /// Makes the step last undone again; answers as ``undo()``.
    public func redo() -> NoteSplice? {
        step { try? self.editor.redo() }
    }

    /// The next change is a step of its own (a paste; the caret moved to
    /// another line), not run on with the typing before it.
    public func cutStep() {
        editor.undoCut()
    }

    /// A change the core makes to the page when asked. Answers it for the
    /// view; changes from elsewhere not yet taken go before it.
    private func step(_ take: () throws -> NoteSplice?) rethrows -> NoteSplice? {
        let theirs = editor.takeRemote().map { apply($0) }
        if !theirs.isEmpty { applyRemote?(theirs) }
        let s = try take().map { apply($0) }
        steps()
        readTags()
        return s
    }

    // MARK: Tags

    /// The known tags to offer for what is typed, without the page's.
    public func tagsOffered(for typed: String) -> [String] {
        (try? editor.tagsOffered(typed: typed)) ?? []
    }

    /// Puts a tag, as typed, on the page, on the device at once.
    func add(tag typed: String) throws {
        try editor.addTag(typed: typed)
        readTags()
    }

    /// Takes a tag off the page: from its own list, and out of its text,
    /// where the word stays (a step for ``undo()``). Answers the text's
    /// change for the view to write, as ``undo()`` does.
    public func remove(tag: String) throws -> NoteSplice? {
        try step { try self.editor.removeTag(tag: tag) }
    }

    /// Sends the tags put on and taken off (they wait while Hearth is out
    /// of reach).
    func sendTags() async throws {
        defer { readTags() }
        try await editor.sendTags()
    }

    /// The page's tags as the core has them now.
    func readTags() {
        let read = (try? editor.tags()) ?? tags
        if read != tags { tags = read }
    }

    /// The tags read once typing pauses: finding them reads the whole
    /// text, which a keystroke must not wait for.
    private func readTagsSoon() {
        readingTags?.cancel()
        readingTags = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(400))
            if !Task.isCancelled { self?.readTags() }
        }
    }

    private func steps() {
        let u = editor.canUndo(), r = editor.canRedo()
        if u != canUndo { canUndo = u }
        if r != canRedo { canRedo = r }
    }

    /// One line changed in place (a tick, a style).
    @discardableResult
    public func replace(_ index: Int, with line: NoteLine) -> NoteSplice? {
        edit(at: index, remove: 1, insert: [line])
    }

    /// The title typed.
    public func setTitle(_ text: String) {
        guard heading == nil, text != title else { return }
        title = text
        editor.setTitle(title: text)
    }

    /// The core said the page changed elsewhere: its changes, applied here
    /// and handed to the view.
    func remoteChanged() {
        let splices = editor.takeRemote().map { apply($0) }
        if !splices.isEmpty { applyRemote?(splices) }
        steps()
        readTags()
        let t = editor.title()
        if t != title {
            title = t
            if heading == nil { titleChanged?(t) }
        }
    }

    /// The page is headed by `words` from now on (nil: by its title).
    func headed(_ words: String?) {
        guard words != heading else { return }
        heading = words
        titleChanged?(firstLine)
    }

    /// The page got Hearth's id.
    func renamed(to new: String) {
        id = new
    }

    /// Leaves the page: what is left is sent and saved. Answers true when
    /// an empty new note was dropped.
    @discardableResult
    public func close() -> Bool {
        left = true
        return editor.close()
    }

    /// A file the page points at, on the device (fetched when not kept):
    /// its local path.
    public func file(_ src: String) async throws -> String {
        try await core.notesFile(path: editor.filePath(src: src))
    }

    /// A file of the page's, by src, as its path in Files.
    public func path(of src: String) -> String {
        editor.filePath(src: src)
    }

    /// Keeps a local file for the page: from here on it reaches it, also
    /// when the app is closed. Answers its number for `addFile`.
    public func keepFile(local: String, name: String, picture: Bool) throws -> Int64 {
        try core.notesKeepFile(page: id, local: local, name: name, picture: picture)
    }

    /// Sends a kept file to the page (a new note is made on Hearth first);
    /// answers the src the line to put in points at. Nil: the core puts
    /// the line in itself, once Hearth can be reached.
    public func addFile(_ kept: Int64) async throws -> String? {
        try await core.notesAddFile(kept: kept)
    }

    /// The clipboard as lines of a page, read by the core as the web
    /// reads a paste (`html`: the clipboard's HTML, empty when it has
    /// none; `plain`: the text as it is). Never fails: without Hearth
    /// the paste is the text as it is.
    public func readPaste(text: String, html: String, plain: Bool) async -> [NoteLine] {
        await core.notesReadPaste(text: text, html: html, plain: plain)
    }

    /// A drawing of the page (its src): its strokes.
    public func readInk(_ src: String) async throws -> InkDrawing {
        try await core.notesReadInk(path: editor.filePath(src: src))
    }

    /// Saves a drawing, merged by stroke id with what its file holds now;
    /// answers the drawing as written.
    public func saveInk(_ src: String, _ drawing: InkDrawing, added: [String], erased: [String]) async throws -> InkDrawing {
        try await core.notesSaveInk(path: editor.filePath(src: src), drawing: drawing, added: added, erased: erased)
    }

    /// A new drawing `column` units wide; answers its src.
    public func newInk(column: Double) async throws -> String {
        try await core.notesNewInk(page: id, column: column)
    }

    /// Applies a splice of the core's to ``lines``; answers the splice the
    /// view applies: the same one, or, when the two are out of step (a
    /// bug), every line replaced by the core's.
    private func apply(_ s: NoteSplice) -> NoteSplice {
        let at = Int(s.at), remove = Int(s.remove)
        guard at + remove <= lines.count else {
            let all = editor.lines()
            let whole = NoteSplice(at: 0, remove: UInt32(lines.count), insert: all)
            lines = all
            return whole
        }
        lines.replaceSubrange(at..<at + remove, with: s.insert)
        return s
    }
}
