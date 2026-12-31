// The note editor's engine: a TextKit 2 text view (UITextView on iPhone and
// iPad, NSTextView on the Mac) whose first paragraph is the title and
// whose other paragraphs are the page's lines, one each, kept in step with
// the core through the NoteSession.
//
// Every change of characters (typing, autocorrection, dictation, paste,
// cut) is read back after the text storage processed it: the paragraphs it
// touched are read as lines (NoteText.line) and sent as one splice. A
// change made here (a tick, a style, a block put in) goes the other way:
// the session first, then the paragraphs are written from the lines.
// Corrections from the core and changes from elsewhere are written the
// same way, with the caret kept where it was.

import HearthCore
import HearthKit
import SwiftUI
#if os(iOS)
import UIKit
#else
import AppKit
#endif

#if os(iOS)
/// What a text storage's change touched (AppKit names it otherwise).
typealias NoteEditActions = NSTextStorage.EditActions
#else
typealias NoteEditActions = NSTextStorageEditActions
#endif

#if os(iOS)
/// The text view, telling its owner when it was first laid out (the open
/// budget's end).
final class NoteTextView: UITextView {
    /// The page's history (NoteUndo): shake to undo, three-finger swipes,
    /// the keyboard's shortcuts and the bar's buttons all undo the same
    /// steps.
    var pageUndo: UndoManager?
    override var undoManager: UndoManager? { pageUndo ?? super.undoManager }
    var firstLayout: (() -> Void)?
    /// After every layout pass (scrolling too): the blocks' views follow.
    var laidOut: (() -> Void)?
    /// Paste asked of the view (`plain`: Paste and Match Style, the
    /// clipboard's text as it is): true when the editor took it.
    var pasteHandler: ((_ plain: Bool) -> Bool)?
    /// The keyboard was asked for before the view was in its window (a
    /// new note): it takes it on arriving there.
    var focusOnWindow = false
    /// The screens' frames made for it (NoteTextFrame): it is in one.
    let frames = NSHashTable<NoteTextFrame>.weakObjects()

    override func paste(_ sender: Any?) {
        if pasteHandler?(false) != true { super.paste(sender) }
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        if focusOnWindow, window != nil {
            focusOnWindow = false
            becomeFirstResponder()
        }
    }

    /// The system's own "paste as plain text", offered whenever there is
    /// text to paste (the view holds no styles of its own to match, so
    /// the system would hide it).
    override func pasteAndMatchStyle(_ sender: Any?) {
        if pasteHandler?(true) != true { super.paste(sender) }
    }

    override func canPerformAction(_ action: Selector, withSender sender: Any?) -> Bool {
        if action == #selector(pasteAndMatchStyle(_:)) { return isEditable && UIPasteboard.general.hasStrings }
        return super.canPerformAction(action, withSender: sender)
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        laidOut?()
        if window != nil, let f = firstLayout {
            firstLayout = nil
            f()
        }
    }
}
#else
/// AppKit exposes the document text as a single text area. The tags' bar
/// and the editable tables laid over it need to be reachable beside it, in
/// document order, without replacing the native text area.
final class NoteScrollView: NSScrollView {
    var groups: [NSView] = [] {
        didSet {
            if oldValue != groups { NSAccessibility.post(element: self, notification: .layoutChanged) }
        }
    }

    override func accessibilityChildren() -> [Any]? {
        let native = super.accessibilityChildren()
        guard !groups.isEmpty else { return native }
        return (native ?? []) + groups
    }

    override func accessibilityHitTest(_ point: NSPoint) -> Any? {
        if let window {
            let p = window.convertPoint(fromScreen: point)
            for group in groups.reversed() where group.visibleRect.contains(group.convert(p, from: nil)) {
                return group.accessibilityHitTest(point)
            }
        }
        return super.accessibilityHitTest(point)
    }
}

final class NoteTextView: NSTextView {
    /// The page's history (NoteUndo): Edit > Undo and Command-Z.
    var pageUndo: UndoManager?
    override var undoManager: UndoManager? { pageUndo ?? super.undoManager }
    var firstLayout: (() -> Void)?
    /// After every layout pass: the blocks' views follow.
    var laidOut: (() -> Void)?
    /// Paste asked of the view (`plain`: Paste and Match Style): true
    /// when the editor took it.
    var pasteHandler: ((_ plain: Bool) -> Bool)?
    /// The keyboard was asked for before the view was in its window (a
    /// new note, opened beside the list): it takes it on arriving there.
    var focusOnWindow = false

    override func paste(_ sender: Any?) {
        if pasteHandler?(false) != true { super.paste(sender) }
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        if focusOnWindow, let window {
            focusOnWindow = false
            window.makeFirstResponder(self)
        }
    }

    override func pasteAsPlainText(_ sender: Any?) {
        if pasteHandler?(true) != true { super.pasteAsPlainText(sender) }
    }

    override func layout() {
        super.layout()
        laidOut?()
        if window != nil, let f = firstLayout {
            firstLayout = nil
            f()
        }
    }
}
#endif

/// The text view's undo manager: the page's history, kept by the core
/// (the person's own steps only: typing, styles, ticks, tables, pastes,
/// blocks; never others' changes). The view's own registrations are off,
/// so the system's Undo (shake, three-finger swipe, Command-Z) and the
/// bar's buttons take the same steps.
final class NoteUndo: UndoManager {
    weak var controller: NoteEditorController?

    override init() {
        super.init()
        disableUndoRegistration()
    }

    override var canUndo: Bool { MainActor.assumeIsolated { controller?.session.canUndo ?? false } }
    override var canRedo: Bool { MainActor.assumeIsolated { controller?.session.canRedo ?? false } }
    override func undo() { MainActor.assumeIsolated { controller?.undo() } }
    override func redo() { MainActor.assumeIsolated { controller?.redo() } }
}

/// The editor of one open page, and what the bar and the format sheet
/// read and do.
@MainActor
@Observable
final class NoteEditorController: NSObject {
    let session: NoteSession
    /// The text view has the keyboard.
    private(set) var editing = false
    /// The line the caret is in (nil in the title), for the format sheet.
    private(set) var caretLine: NoteLine?
    /// The marks typing would use, or the selection's, for the sheet.
    private(set) var caretMarks: NoteMarks = []
    /// A drawing to open in the drawing editor (its line's src).
    var drawing: String?
    /// Says why something asked for could not be done.
    @ObservationIgnored var onProblem: (@MainActor (String) -> Void)?
    /// Add tag was asked for: its sheet is shown over the note.
    var addingTag = false
    /// The tags' bar, laid under the title.
    @ObservationIgnored private var tagBar: BlockView?
    /// The blocks' views laid over their places, by attachment.
    @ObservationIgnored private var blockViews: [ObjectIdentifier: BlockView] = [:]
    /// A table's cell has the caret (Done shows then too).
    var cellEditing = false
    /// The page's work while it is open: started once with the editor and
    /// ended by close (a view's task would start it again each time the
    /// screen came back, and a second run made a new note twice).
    @ObservationIgnored private var running: Task<Void, Never>?
    /// The format panel is in the keyboard's place.
    private(set) var formatOpen = false
    #if os(iOS)
    /// The format panel's host, kept while it is shown.
    @ObservationIgnored private var formatHost: UIHostingController<AnyView>?
    #endif
    /// How many times each drawing was saved here (its block reads it
    /// again when this changes).
    private(set) var inkVersions: [String: Int] = [:]

    @ObservationIgnored let textView: NoteTextView
    /// The text view's undo manager (the page's history in the core).
    @ObservationIgnored private let history = NoteUndo()
    #if os(macOS)
    @ObservationIgnored let scrollView: NoteScrollView
    #endif
    /// The paragraphs' lines' boxes, one per line (index = line).
    @ObservationIgnored private var boxes: [LineBox] = []
    @ObservationIgnored private var text: NoteText
    @ObservationIgnored let colours: HearthColours
    /// What the paragraphs' fragments draw with.
    @ObservationIgnored private let ink: NoteInk
    /// Writing the view from lines: what the storage processes then is
    /// not read back.
    @ObservationIgnored private var applying = false
    /// The core's corrections of the last edit, written after it.
    @ObservationIgnored private var pending: [NoteSplice] = []
    /// Lines whose paragraph held something that is not theirs (a block's
    /// character typed into text): written again from the line.
    @ObservationIgnored private var redraw: Set<Int> = []
    /// The line Return is making, while it is made (an empty last line
    /// has no characters to carry it).
    @ObservationIgnored private var splitting: LineBox?
    /// Which paragraph that line is (the one after the line Return was
    /// typed in): the change Return makes is read back with the
    /// paragraph after it too, which is not the new line.
    @ObservationIgnored private var splittingParagraph = 0

    init(session: NoteSession, colours: HearthColours) {
        self.session = session
        self.colours = colours
        text = NoteText(text: .themed(colours.text), muted: .themed(colours.muted),
                        accent: .themed(colours.accent))
        ink = NoteInk(text: .themed(colours.text), muted: .themed(colours.muted), accent: .themed(colours.accent),
                      codeFill: .themed(colours.fill))
        #if os(iOS)
        textView = NoteTextView(usingTextLayoutManager: true)
        #else
        textView = NoteTextView(usingTextLayoutManager: true)
        scrollView = NoteScrollView()
        #endif
        super.init()
        history.controller = self
        textView.pageUndo = history
        text.host = self
        configure()
        load()
        let page = session
        running = Task { await page.run() }
        session.applyRemote = { [weak self] in self?.apply($0) }
        session.titleChanged = { [weak self] in self?.retitle($0) }
    }

    // MARK: Set-up

    private func configure() {
        let tv = textView
        #if os(iOS)
        tv.backgroundColor = .clear
        tv.textContainerInset = UIEdgeInsets(top: 4, left: 16, bottom: 160, right: 16)
        tv.allowsEditingTextAttributes = false
        tv.isFindInteractionEnabled = true
        tv.alwaysBounceVertical = true
        tv.keyboardDismissMode = .interactive
        tv.isEditable = session.canEdit
        tv.delegate = self
        tv.textStorage.delegate = self
        tv.accessibilityIdentifier = "note.text"
        let tap = UITapGestureRecognizer(target: self, action: #selector(tapped(_:)))
        tap.delegate = self
        tv.addGestureRecognizer(tap)
        #else
        tv.drawsBackground = false
        tv.textContainerInset = NSSize(width: 28, height: 16)
        tv.isRichText = true
        tv.importsGraphics = false
        tv.allowsUndo = true
        tv.usesFindBar = true
        tv.isIncrementalSearchingEnabled = true
        tv.isEditable = session.canEdit
        tv.isVerticallyResizable = true
        tv.isHorizontallyResizable = false
        tv.autoresizingMask = [.width]
        tv.textContainer?.widthTracksTextView = true
        tv.maxSize = NSSize(width: CGFloat.greatestFiniteMagnitude, height: CGFloat.greatestFiniteMagnitude)
        // No width of its own: the text view takes the scroll view's, so the
        // note never pushes the list beside it out of the window.
        tv.minSize = NSSize(width: 0, height: 0)
        tv.frame = NSRect(x: 0, y: 0, width: 400, height: 400)
        scrollView.hasHorizontalScroller = false
        scrollView.autohidesScrollers = true
        tv.delegate = self
        tv.textStorage?.delegate = self
        tv.setAccessibilityIdentifier("note.text")
        scrollView.documentView = tv
        scrollView.hasVerticalScroller = true
        scrollView.drawsBackground = false
        let click = NSClickGestureRecognizer(target: self, action: #selector(clicked(_:)))
        click.delegate = self
        tv.addGestureRecognizer(click)
        #endif
        tv.textLayoutManager?.delegate = self
        tv.pasteHandler = { [weak self] plain in self?.pasteClipboard(plain: plain) ?? false }
        tv.firstLayout = { [weak self] in self?.session.shown() }
        tv.laidOut = { [weak self] in self?.placeBlocks() }
    }

    /// The whole page written from the session.
    private func load() {
        let lines = session.lines
        let markers = NoteLines.markers(lines)
        boxes = lines.indices.map { LineBox(lines[$0], marker: markers[$0]) }
        applying = true
        storage.setAttributedString(text.page(title: session.firstLine, lines: lines, boxes: boxes))
        applying = false
        #if os(iOS)
        textView.typingAttributes = text.typing(lines.first ?? .make(.paragraph), box: boxes.first ?? LineBox(.make(.paragraph)))
        #endif
    }

    /// The type size changed: the page is written again in it.
    func textSizeChanged() {
        let selection = selectedRange
        load()
        selectedRange = NSRange(location: min(selection.location, storage.length), length: 0)
    }

    // MARK: Platform plumbing

    private var storage: NSTextStorage {
        #if os(iOS)
        textView.textStorage
        #else
        textView.textStorage!
        #endif
    }

    private var selectedRange: NSRange {
        get {
            #if os(iOS)
            textView.selectedRange
            #else
            textView.selectedRange()
            #endif
        }
        set {
            #if os(iOS)
            textView.selectedRange = newValue
            #else
            textView.setSelectedRange(newValue)
            #endif
        }
    }

    /// Ends editing (the Done button).
    /// Leaves the page: what is left is sent and saved, and the run ends.
    /// Answers true when an empty new note was dropped.
    func close() -> Bool {
        let dropped = session.close()
        running = nil
        // Its view holds the editor.
        tagBar?.view.removeFromSuperview()
        tagBar = nil
        return dropped
    }

    func done() {
        #if os(iOS)
        // The text view, or a table's cell.
        textView.window?.endEditing(true)
        #else
        textView.window?.makeFirstResponder(nil)
        #endif
    }

    /// The keyboard again where the caret is (the note moved to the app's
    /// other frame).
    func focusAgain() {
        guard session.canEdit else { return }
        #if os(iOS)
        if textView.window == nil { textView.focusOnWindow = true } else { textView.becomeFirstResponder() }
        #else
        textView.window?.makeFirstResponder(textView)
        #endif
    }

    /// Starts editing at the end of the page (a new note opens so).
    func focusEnd() {
        guard session.canEdit else { return }
        #if os(iOS)
        textView.becomeFirstResponder()
        #else
        textView.window?.makeFirstResponder(textView)
        #endif
        selectedRange = NSRange(location: storage.length, length: 0)
    }

    /// Starts editing at the start of the text below the title (the title's
    /// end in a note of only a title).
    func focusBelowTitle() {
        guard session.canEdit else { return }
        focusEnd()
        let title = range(ofParagraphAt: 0)
        selectedRange = NSRange(location: min(title.location + title.length + 1, storage.length), length: 0)
    }

    /// Starts editing in the title (a new, empty note).
    func focusTitle() {
        guard session.canEdit else { return }
        #if os(iOS)
        // Not in its window yet: the view takes the keyboard on arriving.
        if textView.window == nil {
            textView.focusOnWindow = true
        } else {
            textView.becomeFirstResponder()
        }
        #else
        // A new note's view may not be in its window yet when this runs
        // (more so while the live connection redraws the list): asked of
        // no window, the keyboard stayed with nothing and what the person
        // typed went nowhere. The view takes it on arriving instead.
        if let window = textView.window {
            window.makeFirstResponder(textView)
        } else {
            textView.focusOnWindow = true
        }
        #endif
        selectedRange = NSRange(location: 0, length: 0)
    }

    /// Aa: the format panel in the keyboard's place, or the keyboard back
    /// (iPhone and iPad; the Mac's is a popover).
    func toggleFormat() {
        #if os(iOS)
        if formatOpen {
            formatOpen = false
            textView.inputView = nil
            formatHost = nil
            textView.reloadInputViews()
            return
        }
        let host = UIHostingController(rootView: AnyView(FormatPanel(controller: self).environment(\.colours, colours)))
        host.view.backgroundColor = .clear
        // The keyboard's usual height; the panel scrolls nothing.
        host.view.frame = CGRect(x: 0, y: 0, width: textView.bounds.width, height: 300)
        host.view.autoresizingMask = [.flexibleWidth]
        formatHost = host
        formatOpen = true
        textView.inputView = host.view
        if textView.isFirstResponder {
            textView.reloadInputViews()
        } else {
            textView.becomeFirstResponder()
        }
        #endif
    }

    /// The system's find bar over the note.
    func find() {
        #if os(iOS)
        textView.findInteraction?.presentFindNavigator(showingReplace: false)
        #else
        let item = NSMenuItem()
        item.tag = Int(NSFindPanelAction.showFindPanel.rawValue)
        textView.performFindPanelAction(item)
        #endif
    }

    /// The page as plain text (the share sheet's).
    var plainText: String {
        ([session.firstLine] + session.lines.map(\.plain)).joined(separator: "\n")
    }

    // MARK: Paragraphs

    private var ns: NSString { storage.string as NSString }

    /// How many line ends lie in `range` of `s`.
    private static func breaks(_ s: NSString, _ range: NSRange) -> Int {
        var n = 0
        var buffer = [unichar](repeating: 0, count: 4096)
        var at = range.location
        let end = range.location + range.length
        while at < end {
            let len = min(4096, end - at)
            s.getCharacters(&buffer, range: NSRange(location: at, length: len))
            for i in 0..<len where buffer[i] == 10 { n += 1 }
            at += len
        }
        return n
    }

    /// The paragraph a character offset is in (0: the title).
    private func paragraph(at offset: Int) -> Int {
        Self.breaks(ns, NSRange(location: 0, length: min(offset, ns.length)))
    }

    /// Where paragraph `p` starts.
    private func start(of p: Int) -> Int {
        guard p > 0 else { return 0 }
        let s = ns
        var seen = 0
        var buffer = [unichar](repeating: 0, count: 4096)
        var at = 0
        while at < s.length {
            let len = min(4096, s.length - at)
            s.getCharacters(&buffer, range: NSRange(location: at, length: len))
            for i in 0..<len where buffer[i] == 10 {
                seen += 1
                if seen == p { return at + i + 1 }
            }
            at += len
        }
        return s.length
    }

    /// Paragraph `p`'s characters without its line end, from `from` (its
    /// start).
    private func range(ofParagraphAt from: Int) -> NSRange {
        let s = ns
        let found = s.range(of: "\n", range: NSRange(location: from, length: s.length - from))
        let end = found.location == NSNotFound ? s.length : found.location
        return NSRange(location: from, length: end - from)
    }

    // MARK: Reading the view's changes

    /// The storage processed a change of characters: the paragraphs it
    /// touched are read as lines and sent.
    fileprivate func processed(_ mask: NoteEditActions, _ edited: NSRange) {
        guard !applying, mask.contains(.editedCharacters) else { return }
        let s = ns
        let p0 = Self.breaks(s, NSRange(location: 0, length: edited.location))
        let p1 = p0 + Self.breaks(s, edited)
        let total = p1 + Self.breaks(s, NSRange(location: edited.upperBound, length: s.length - edited.upperBound)) + 1
        // How many of the paragraphs before the change it replaced.
        let replaced = (p1 - p0 + 1) - (total - (boxes.count + 1))
        var from = s.range(of: "\n", options: .backwards, range: NSRange(location: 0, length: edited.location)).upperBoundOrZero
        var lines: [NoteLine] = []
        var newBoxes: [LineBox] = []
        var seen = Set<ObjectIdentifier>()
        var newTitle: String?
        for p in p0...p1 {
            let r = range(ofParagraphAt: from)
            let whole = NSRange(location: r.location, length: min(r.length + 1, s.length - r.location))
            if p == 0 {
                newTitle = s.substring(with: r)
                restyleTitle(whole)
            } else {
                let para = storage.attributedSubstring(from: r)
                var line = NoteText.line(of: para)
                // The page's last line, empty, has no characters to hold its
                // line: typing's attributes do (set by Return).
                // The caret's line, that is: an empty last line the caret
                // is not in stays the line it was (read from typing's
                // attributes it became a copy of the line typed in above
                // it: an empty item after every list).
                let caretAtEnd = selectedRange.location >= s.length
                let made = p == splittingParagraph ? splitting : nil
                if para.length == 0, r.location == s.length,
                   let typed = made ?? (caretAtEnd ? textView.typingAttributes[.noteLine] as? LineBox : boxes.last) {
                    line = typed.line
                } else if para.length == 0, r.location < s.length,
                          let held = made ?? storage.attribute(.noteLine, at: r.location, effectiveRange: nil) as? LineBox {
                    // An empty line that is not the last: its line end
                    // carries its line. Read as plain text, Return in a
                    // list above another line left the list (the new
                    // note's first Return leaves such a line below).
                    line = held.line
                }
                let old = para.length > 0 ? para.attribute(.noteLine, at: 0, effectiveRange: nil) as? LineBox : nil
                if let old, !seen.insert(ObjectIdentifier(old)).inserted {
                    // A paste's further paragraphs share the first one's
                    // line: they are new lines, carrying nothing.
                    line.carry = ""
                    line.checked = false
                }
                // A block's character left in text (or text in a block's
                // paragraph): the paragraph is written again from its line.
                let blockChars = para.string.contains("\u{FFFC}") && !line.runs.contains { !$0.chip.isEmpty }
                if (line.isBlock ? para.string != "\u{FFFC}" : blockChars) { redraw.insert(p - 1) }
                let box = LineBox(line)
                restyle(line, whole)
                storage.addAttribute(.noteLine, value: box, range: whole)
                lines.append(line)
                newBoxes.append(box)
            }
            from = r.upperBound + 1
        }
        let at = max(p0, 1) - 1
        let remove = replaced - (p0 == 0 ? 1 : 0)
        guard remove >= 0, at + remove <= boxes.count else {
            // The view and the lines disagree (a bug): the page is written
            // again from the session, which keeps what the core holds.
            DispatchQueue.main.async { [weak self] in self?.textSizeChanged() }
            return
        }
        boxes.replaceSubrange(at..<at + remove, with: newBoxes)
        if let newTitle { session.setTitle(newTitle) }
        if let fix = session.edit(at: at, remove: remove, insert: lines) { pending.append(fix) }
    }

    /// After the text view's change: the core's corrections, lines to
    /// write again, markers, the caret's line; the keystroke's time.
    private func afterEdit() {
        let fixes = pending
        pending = []
        if !fixes.isEmpty { write(fixes) }
        if !redraw.isEmpty {
            let lines = session.lines
            let again = redraw.filter { $0 < lines.count }.sorted()
            redraw = []
            write(again.map { NoteSplice(at: UInt32($0), remove: 1, insert: [lines[$0]]) })
        }
        refreshMarkers()
        caretMoved()
        session.keyHandled()
    }

    /// The title's look, whatever was typed into it.
    private func restyleTitle(_ r: NSRange) {
        guard r.length > 0 else { return }
        storage.setAttributes(text.titleAttributes(), range: r)
    }

    /// A paragraph's look from its line (attributes only, the characters
    /// as they are): `r` is the paragraph with its line end.
    private func restyle(_ line: NoteLine, _ r: NSRange) {
        guard !line.isBlock, r.length > 0 else { return }
        let base = NoteText.font(line)
        storage.addAttribute(.paragraphStyle, value: text.paragraphStyle(line), range: r)
        storage.enumerateAttributes(in: r) { attrs, sub, _ in
            guard attrs[.attachment] == nil else { return }
            let marks = NoteMarks(rawValue: attrs[.noteMarks] as? Int ?? 0)
            let link = (attrs[.noteRun] as? RunInfo)?.link ?? ""
            for key in [NSAttributedString.Key.underlineStyle, .strikethroughStyle, .backgroundColor] {
                storage.removeAttribute(key, range: sub)
            }
            storage.addAttributes(text.display(marks, base: base, link: link, done: NoteText.done(line)), range: sub)
        }
    }

    // MARK: Writing lines into the view

    /// Writes splices of lines (already in the session) into the view,
    /// the caret kept where it was.
    private func write(_ splices: [NoteSplice]) {
        guard !splices.isEmpty else { return }
        var selection = selectedRange
        applying = true
        storage.beginEditing()
        for s in splices {
            let at = Int(s.at), remove = Int(s.remove)
            let count = boxes.count
            guard at + remove <= count else { continue }
            let markers = NoteLines.markers(s.insert)
            let newBoxes = s.insert.indices.map { LineBox(s.insert[$0], marker: markers[$0]) }
            let reachesEnd = at + remove == count
            let begin = start(of: at + 1)
            var range: NSRange
            let out = NSMutableAttributedString()
            if !reachesEnd {
                range = NSRange(location: begin, length: start(of: at + 1 + remove) - begin)
                for (i, line) in s.insert.enumerated() { out.append(text.paragraph(line, box: newBoxes[i], last: false)) }
            } else if s.insert.isEmpty {
                // The last lines go with the line end before them.
                range = NSRange(location: begin - 1, length: storage.length - begin + 1)
            } else if remove == 0 {
                // Lines added at the end: a line end after the last one.
                range = NSRange(location: storage.length, length: 0)
                // After an empty title (nothing to read them from): the
                // title's own.
                let prior = storage.length > 0 ? storage.attributes(at: storage.length - 1, effectiveRange: nil)
                    : text.titleAttributes()
                out.append(NSAttributedString(string: "\n", attributes: prior))
                for (i, line) in s.insert.enumerated() {
                    out.append(text.paragraph(line, box: newBoxes[i], last: i == s.insert.count - 1))
                }
            } else {
                range = NSRange(location: begin, length: storage.length - begin)
                for (i, line) in s.insert.enumerated() {
                    out.append(text.paragraph(line, box: newBoxes[i], last: i == s.insert.count - 1))
                }
            }
            storage.replaceCharacters(in: range, with: out)
            boxes.replaceSubrange(at..<at + remove, with: newBoxes)
            selection = Self.moved(selection, by: range, to: out.length)
        }
        storage.endEditing()
        applying = false
        selectedRange = NSRange(location: min(selection.location, storage.length),
                                length: min(selection.length, storage.length - min(selection.location, storage.length)))
        refreshMarkers()
    }

    /// A selection after `old` was replaced by `count` characters: moved
    /// with what follows, kept at its offset inside.
    static func moved(_ sel: NSRange, by old: NSRange, to count: Int) -> NSRange {
        if sel.location >= old.upperBound {
            return NSRange(location: sel.location - old.length + count, length: sel.length)
        }
        if sel.location >= old.location {
            return NSRange(location: old.location + min(sel.location - old.location, max(0, count - 1)), length: 0)
        }
        return sel
    }

    /// Changes from elsewhere.
    private func apply(_ splices: [NoteSplice]) {
        write(splices)
    }

    /// The title changed from elsewhere (not while it is being typed).
    private func retitle(_ title: String) {
        let r = range(ofParagraphAt: 0)
        guard (ns.substring(with: r)) != title else { return }
        var selection = selectedRange
        applying = true
        storage.replaceCharacters(in: r, with: text.title(title, last: true))
        applying = false
        selection = Self.moved(selection, by: r, to: (title as NSString).length + 1)
        selectedRange = selection
    }

    // MARK: Undo

    /// Takes back the person's last step (the bar's Undo, a shake, a
    /// three-finger swipe); the caret goes to the end of what it put back.
    func undo() { stepped(session.undo()) }

    /// Makes the step last undone again.
    func redo() { stepped(session.redo()) }

    private func stepped(_ s: NoteSplice?) {
        guard let s else { return }
        write([s])
        // The last line the step put back (or the line before the ones it
        // took away); paragraph 0 is the title.
        let p = min(Int(s.at) + s.insert.count, boxes.count)
        let caret = NSMaxRange(range(ofParagraphAt: start(of: p)))
        selectedRange = NSRange(location: min(caret, storage.length), length: 0)
        textView.scrollRangeToVisible(selectedRange)
        caretMoved()
        placeBlocks()
    }

    /// Lines changed here: the session first, then the view.
    func replaceLines(at: Int, remove: Int, insert: [NoteLine]) {
        let fix = session.edit(at: at, remove: remove, insert: insert)
        write([NoteSplice(at: UInt32(at), remove: UInt32(remove), insert: insert)] + (fix.map { [$0] } ?? []))
        caretMoved()
    }

    /// The lists' bullets and numbers, worked out again; the paragraphs
    /// whose marker changed are drawn again.
    private func refreshMarkers() {
        let markers = NoteLines.markers(session.lines)
        guard markers.count == boxes.count, let lm = textView.textLayoutManager,
              let cs = lm.textContentManager as? NSTextContentStorage else { return }
        let origin = cs.documentRange.location
        var changed: [Int] = []
        for i in boxes.indices where boxes[i].marker != markers[i] {
            boxes[i].marker = markers[i]
            changed.append(i)
        }
        for i in changed {
            let r = range(ofParagraphAt: start(of: i + 1))
            if let from = cs.location(origin, offsetBy: r.location), let to = cs.location(from, offsetBy: r.length),
               let tr = NSTextRange(location: from, end: to) {
                lm.invalidateLayout(for: tr)
            }
        }
    }

    // MARK: The caret

    /// The line the caret is in (nil in the title).
    private var caretIndex: Int? {
        let p = paragraph(at: selectedRange.location)
        return p == 0 ? nil : p - 1
    }

    /// The lines the selection touches.
    private var selectedLines: ClosedRange<Int>? {
        let sel = selectedRange
        let a = paragraph(at: sel.location), b = paragraph(at: sel.upperBound)
        guard b >= 1 else { return nil }
        return max(a, 1) - 1...b - 1
    }

    fileprivate func caretMoved() {
        let i = caretIndex
        caretLine = i.flatMap { $0 < session.lines.count ? session.lines[$0] : nil }
        let sel = selectedRange
        let attrs = sel.length > 0 && sel.location < storage.length
            ? storage.attributes(at: sel.location, effectiveRange: nil) : textView.typingAttributes
        caretMarks = NoteMarks(rawValue: attrs[.noteMarks] as? Int ?? 0)
    }

    // MARK: Keys

    /// A change the view is about to make: Return and Delete keep lists,
    /// code and blocks as Apple Notes keeps them; anything else goes on.
    fileprivate func shouldChange(_ range: NSRange, _ replacement: String) -> Bool {
        session.keyBegan()
        guard session.canEdit else { return false }
        let lines = session.lines
        // Delete across a line end (at a line's start, or forward at the
        // end of the one before): the line after it is `index`.
        if replacement.isEmpty, range.length == 1, range.location < ns.length, ns.character(at: range.location) == 10 {
            let index = paragraph(at: range.location)
            guard index < lines.count else { return true }
            // Nothing joins the heading of a diary's day.
            return joining(index, lines) && (index > 0 || session.heading == nil)
        }
        let p = paragraph(at: range.location)
        if p == 0, session.heading != nil {
            // The heading is not typed in: a change reaching past it is
            // made to the lines alone.
            let rest = belowHeading(range)
            if rest.length > 0 { insert(replacement, at: rest) }
            return false
        }
        // The title, and changes across lines: as typed.
        guard p >= 1, p - 1 < lines.count else { return true }
        let index = p - 1
        let line = lines[index]
        let paraStart = start(of: p)
        if line.isBlock { return atBlock(index, paragraph: p, start: paraStart, range, replacement) }
        guard replacement == "\n" else { return true }
        if line.kind == .code {
            insert("\u{2028}", at: range)
            return false
        }
        if range.length == 0, let left = NoteLines.leaving(line) {
            replaceLines(at: index, remove: 1, insert: [left])
            selectedRange = NSRange(location: start(of: p), length: 0)
            afterEdit()
            return false
        }
        split(at: range, line: line, paragraph: p)
        return false
    }

    /// The part of `range` below the heading of a diary's day; the whole
    /// range on any other page.
    private func belowHeading(_ range: NSRange) -> NSRange {
        guard session.heading != nil else { return range }
        let body = start(of: 1)
        return range.location >= body ? range : NSRange(location: body, length: max(0, range.upperBound - body))
    }

    /// Delete at the start of line `index`: an item leaves its list (a
    /// level at a time), a quote ends, a block before it (or the line
    /// itself, a block) is selected first; otherwise the lines join.
    private func joining(_ index: Int, _ lines: [NoteLine]) -> Bool {
        let line = lines[index]
        let p = index + 1
        if line.isBlock || (index > 0 && lines[index - 1].isBlock) {
            let block = line.isBlock ? p : p - 1
            selectedRange = NSRange(location: start(of: block), length: 1)
            return false
        }
        if line.isItem || line.quote > 0 {
            var out = line
            if line.isItem {
                out = NoteLines.indented(line, by: -1) ?? {
                    var l = line
                    l.kind = .paragraph
                    l.depth = 0
                    return l
                }()
            } else {
                out = NoteLines.quoted(line)
            }
            replaceLines(at: index, remove: 1, insert: [out])
            selectedRange = NSRange(location: start(of: p), length: 0)
            afterEdit()
            return false
        }
        return true
    }

    /// A key at a block's line: Delete selects it, then deletes it; text
    /// or Return makes a new line before it (at its start) or after it.
    private func atBlock(_ index: Int, paragraph p: Int, start paraStart: Int, _ range: NSRange, _ replacement: String) -> Bool {
        let blockRange = NSRange(location: paraStart, length: 1)
        // A deletion reaching past the block: as typed (the lines it
        // leaves are read back whole).
        if replacement.isEmpty, range.length > 1 { return true }
        if replacement.isEmpty {
            if selectedRange == blockRange {
                replaceLines(at: index, remove: 1, insert: [])
                selectedRange = NSRange(location: min(start(of: p), storage.length), length: 0)
                afterEdit()
            } else {
                selectedRange = blockRange
            }
            return false
        }
        let before = range.location == paraStart && selectedRange != blockRange
        let typed = replacement == "\n" ? [NoteRun]() : [NoteRun.plain(replacement)]
        let at = before ? index : index + 1
        replaceLines(at: at, remove: 0, insert: [.make(.paragraph, runs: typed)])
        let caret = start(of: at + 1) + (replacement == "\n" ? 0 : (replacement as NSString).length)
        selectedRange = NSRange(location: caret, length: 0)
        afterEdit()
        return false
    }

    /// Return in a line: the text after the caret goes to the line Return
    /// makes (the list's next item, body after a heading).
    private func split(at range: NSRange, line: NoteLine, paragraph p: Int) {
        let next = NoteLines.next(after: line)
        let box = LineBox(next)
        splitting = box
        splittingParagraph = p + 1
        defer { splitting = nil }
        storage.beginEditing()
        let attrs = range.location > 0 ? storage.attributes(at: range.location - 1, effectiveRange: nil)
            : storage.attributes(at: 0, effectiveRange: nil)
        storage.replaceCharacters(in: range, with: NSAttributedString(string: "\n", attributes: attrs))
        let after = range.location + 1
        let r = self.range(ofParagraphAt: after)
        storage.addAttribute(.noteLine, value: box, range: NSRange(location: r.location, length: min(r.length + 1, storage.length - r.location)))
        storage.endEditing()
        selectedRange = NSRange(location: after, length: 0)
        // The new line's own box (made when its paragraph was read).
        textView.typingAttributes = text.typing(next, box: boxes.indices.contains(p) ? boxes[p] : box)
        afterEdit()
    }

    /// Characters put in at a range by the editor itself (a line break in
    /// code).
    private func insert(_ s: String, at range: NSRange) {
        let attrs = range.location > 0 ? storage.attributes(at: range.location - 1, effectiveRange: nil) : [:]
        storage.replaceCharacters(in: range, with: NSAttributedString(string: s, attributes: attrs))
        selectedRange = NSRange(location: range.location + (s as NSString).length, length: 0)
        afterEdit()
    }

    // MARK: Paste

    /// The clipboard's text and its HTML (empty: none).
    private static func clipboard() -> (text: String, html: String) {
        #if os(iOS)
        let board = UIPasteboard.general
        var html = ""
        switch board.value(forPasteboardType: "public.html") {
        case let s as String: html = s
        case let d as Data: html = String(data: d, encoding: .utf8) ?? String(data: d, encoding: .utf16) ?? ""
        default: break
        }
        return (board.string ?? "", html)
        #else
        let board = NSPasteboard.general
        return (board.string(forType: .string) ?? "", board.string(forType: .html) ?? "")
        #endif
    }

    /// Paste asked of the text view. The core reads the clipboard as the
    /// web does (a table or Markdown by Hearth's reader, formatted HTML
    /// by the web editor's rules, else the text as it is; `plain`: the
    /// text as it is, always) and the lines go in at the caret. False
    /// when there is no text to paste: the view's own paste runs.
    fileprivate func pasteClipboard(plain: Bool) -> Bool {
        guard session.canEdit else { return false }
        let clip = Self.clipboard()
        guard !clip.text.isEmpty || !clip.html.isEmpty else { return false }
        Task { [weak self] in
            guard let self else { return }
            let lines = await self.session.readPaste(text: clip.text, html: plain ? "" : clip.html, plain: plain)
            self.paste(lines, text: clip.text)
        }
        return true
    }

    /// `pasted` (the clipboard as lines) put over the selection; `text`
    /// is the clipboard's text, which code takes as it is. The core
    /// decides what the lines become and where the caret ends
    /// (hearth-core-notes' paste), the same as on Android.
    func paste(_ pasted: [NoteLine], text: String) {
        // A paste is a step of its own, never run on with the typing.
        session.cutStep()
        var sel = belowHeading(selectedRange)
        // A selection across lines goes first, as Delete takes it; the
        // paste then lands at a caret.
        if sel.length > 0, paragraph(at: sel.location) != paragraph(at: sel.upperBound) {
            storage.replaceCharacters(in: sel, with: "")
            sel = NSRange(location: sel.location, length: 0)
            selectedRange = sel
            afterEdit()
        }
        let p = paragraph(at: sel.location)
        let from = start(of: p)
        let a = UInt32(sel.location - from), b = UInt32(sel.upperBound - from)
        var caret: Int
        if p == 0 {
            // In the title: the first pasted line's words are the
            // title's, the rest the page's first lines.
            let title = ns.substring(with: range(ofParagraphAt: 0))
            let fitted = notePasteTitle(title: title, from: a, to: b, pasted: pasted)
            session.setTitle(fitted.title)
            retitle(fitted.title)
            if !fitted.lines.isEmpty { replaceLines(at: 0, remove: 0, insert: fitted.lines) }
            caret = fitted.inTitle ? Int(fitted.caret) : start(of: Int(fitted.caretLine) + 1) + Int(fitted.caret)
        } else {
            let lines = session.lines
            guard p - 1 < lines.count else { return }
            let fitted = notePaste(target: lines[p - 1], from: a, to: b, pasted: pasted, text: text)
            replaceLines(at: p - 1, remove: 1, insert: fitted.lines)
            caret = start(of: p + Int(fitted.caretLine)) + Int(fitted.caret)
        }
        caret = min(caret, storage.length)
        selectedRange = NSRange(location: caret, length: 0)
        textView.scrollRangeToVisible(NSRange(location: caret, length: 0))
        afterEdit()
    }

    // MARK: The format sheet and the bar

    /// A text style for the selected lines.
    func setStyle(_ style: NoteTextStyle) {
        mapSelected { NoteLines.styled($0, style) }
    }

    /// A list on or off for the selected lines.
    func toggleList(_ list: NoteListStyle) {
        guard let r = selectedLines else { return }
        let lines = session.lines
        let kind: NoteLineKind = list == .bullet ? .bullet : list == .numbered ? .numbered : .task
        let allOn = r.allSatisfy { lines[$0].kind == kind || lines[$0].isBlock }
        mapSelected { l in
            if allOn { return l.kind == kind ? NoteLines.toggled(l, list) : l }
            return l.kind == kind ? l : NoteLines.toggled(l, list)
        }
    }

    /// The selected items one level in or out.
    func indent(_ step: Int) {
        mapSelected { NoteLines.indented($0, by: step) ?? $0 }
    }

    /// A quote on or off.
    func toggleQuote() {
        mapSelected { NoteLines.quoted($0) }
    }

    /// A mark on or off: over the selection, or for what is typed next.
    func toggleMark(_ mark: NoteMarks) {
        let sel = selectedRange
        if sel.length == 0 {
            var attrs = textView.typingAttributes
            var marks = NoteMarks(rawValue: attrs[.noteMarks] as? Int ?? 0)
            if marks.contains(mark) { marks.remove(mark) } else { marks.insert(mark) }
            attrs[.noteMarks] = marks.rawValue
            let base = caretLine.map(NoteText.font) ?? NoteText.titleFont
            attrs.merge(text.display(marks, base: base, link: "")) { $1 }
            if !marks.contains(.underline) { attrs[.underlineStyle] = nil }
            if !marks.contains(.strike) { attrs[.strikethroughStyle] = nil }
            if !marks.contains(.highlight) && !marks.contains(.code) { attrs[.backgroundColor] = nil }
            textView.typingAttributes = attrs
            caretMarks = marks
            return
        }
        var allOn = true
        storage.enumerateAttribute(.noteMarks, in: sel) { v, _, stop in
            if !NoteMarks(rawValue: v as? Int ?? 0).contains(mark) {
                allOn = false
                stop.pointee = true
            }
        }
        var runs: [(NSRange, NoteMarks)] = []
        storage.enumerateAttribute(.noteMarks, in: sel) { v, r, _ in
            var m = NoteMarks(rawValue: v as? Int ?? 0)
            if allOn { m.remove(mark) } else { m.insert(mark) }
            runs.append((r, m))
        }
        applying = true
        storage.beginEditing()
        for (r, m) in runs { storage.addAttribute(.noteMarks, value: m.rawValue, range: r) }
        storage.endEditing()
        applying = false
        rereadSelected()
        selectedRange = sel
    }

    /// The selected paragraphs read again and sent (after their marks
    /// changed), then written from the session's lines.
    private func rereadSelected() {
        guard let r = selectedLines else { return }
        let lines = r.map { i -> NoteLine in
            let p = range(ofParagraphAt: start(of: i + 1))
            return NoteText.line(of: storage.attributedSubstring(from: p))
        }
        replaceLines(at: r.lowerBound, remove: r.count, insert: lines)
    }

    /// The selected lines changed by `f`.
    private func mapSelected(_ f: (NoteLine) -> NoteLine) {
        guard let r = selectedLines else { return }
        let sel = selectedRange
        let lines = session.lines
        let changed = r.map { f(lines[$0]) }
        guard changed != Array(lines[r]) else { return }
        replaceLines(at: r.lowerBound, remove: r.count, insert: changed)
        selectedRange = NSRange(location: min(sel.location, storage.length), length: min(sel.length, storage.length - min(sel.location, storage.length)))
        typeIntoEmptyLine()
        caretMoved()
    }

    /// The caret is in an empty line: what is typed next takes that
    /// line's kind. The page's last line, empty, has no characters to
    /// carry its line, so typing's attributes do (as after Return); left
    /// as they were, a list or a style chosen for the empty line was
    /// lost with the first letter typed.
    private func typeIntoEmptyLine() {
        guard selectedRange.length == 0, let i = caretIndex, i < session.lines.count, i < boxes.count,
              range(ofParagraphAt: start(of: i + 1)).length == 0 else { return }
        textView.typingAttributes = text.typing(session.lines[i], box: boxes[i])
    }

    /// A block put in at the caret, with an empty line after it to go on
    /// typing in; the caret goes there.
    func insertBlock(_ block: NoteLine) {
        let lines = session.lines
        let index = caretIndex
        var at: Int
        var remove = 0
        if let i = index, i < lines.count {
            let l = lines[i]
            if !l.isBlock && l.plain.isEmpty && l.kind == .paragraph {
                at = i
                remove = 1
            } else {
                at = i + 1
            }
        } else {
            at = 0
        }
        let follows = at + remove < lines.count && lines[at + remove].kind == .paragraph && lines[at + remove].plain.isEmpty
        let insert = follows ? [block] : [block, .make(.paragraph)]
        replaceLines(at: at, remove: remove, insert: insert)
        selectedRange = NSRange(location: start(of: at + 2), length: 0)
        // A new table's first cell takes the caret once it is shown.
        let b = start(of: at + 1)
        if block.kind == .table, b < storage.length,
           let a = storage.attribute(.attachment, at: b, effectiveRange: nil) as? NoteBlockAttachment {
            a.focusOnShow = true
        }
        caretMoved()
    }

    /// A checklist's tick turned (a tap on its circle).
    func tick(_ index: Int) {
        guard session.canEdit, index < session.lines.count else { return }
        let sel = selectedRange
        replaceLines(at: index, remove: 1, insert: [NoteLines.ticked(session.lines[index])])
        selectedRange = sel
    }

    #if os(iOS)
    @objc private func tapped(_ g: UITapGestureRecognizer) {
        if let i = checkbox(at: g.location(in: textView)) { tick(i) }
    }
    #else
    @objc private func clicked(_ g: NSClickGestureRecognizer) {
        if let i = checkbox(at: g.location(in: textView)) { tick(i) }
    }
    #endif

    /// The checklist line whose circle is at a point of the text view.
    fileprivate func checkbox(at point: CGPoint) -> Int? {
        guard let lm = textView.textLayoutManager else { return nil }
        #if os(iOS)
        let p = CGPoint(x: point.x - textView.textContainerInset.left, y: point.y - textView.textContainerInset.top)
        #else
        let p = CGPoint(x: point.x - textView.textContainerOrigin.x, y: point.y - textView.textContainerOrigin.y)
        #endif
        guard let f = lm.textLayoutFragment(for: p) as? NoteLineFragment, f.checkboxContains(p),
              let cs = lm.textContentManager as? NSTextContentStorage else { return nil }
        let offset = cs.offset(from: cs.documentRange.location, to: f.rangeInElement.location)
        let para = paragraph(at: offset)
        return para >= 1 ? para - 1 : nil
    }

    // MARK: Tags

    /// Lays the tags' bar under the title.
    func show(tagBar bar: NoteTagBar) {
        // The one of the screen before (the app's frame changed).
        tagBar?.view.removeFromSuperview()
        let root = AnyView(bar.environment(\.colours, colours))
        #if os(iOS)
        let host = UIHostingController(rootView: root)
        // At the note's top it lies near the bar of the screen, whose
        // height is no part of it.
        host.safeAreaRegions = []
        host.view.backgroundColor = .clear
        tagBar = BlockView(view: host.view, host: host)
        #else
        let host = NSHostingView(rootView: root)
        tagBar = BlockView(view: group(host, label: "Tags", identifier: "note.tags"), host: host)
        #endif
        placeBlocks()
    }

    /// The tags' bar is this high now: the space after the title follows.
    func makeRoom(forTags height: CGFloat) {
        guard abs(height - text.tagsHeight) > 0.5 else { return }
        text.tagsHeight = height
        applying = true
        restyleTitle(NSRange(location: 0, length: min(range(ofParagraphAt: 0).length + 1, storage.length)))
        applying = false
        placeBlocks()
    }

    /// Takes a tag off the note; its words in the text stay, and the caret
    /// where it is.
    func takeOff(tag: String) throws {
        guard let s = try session.remove(tag: tag) else { return }
        write([s])
        caretMoved()
        placeBlocks()
    }

    /// Puts the tags' bar just below the title's last line. It joins the
    /// text view once that has its width: laid out narrower, it would say
    /// it is higher than it is.
    private func placeTagBar(_ lm: NSTextLayoutManager, x: CGFloat, top: CGFloat, width: CGFloat) {
        guard let bar = tagBar?.view, let f = lm.textLayoutFragment(for: lm.documentRange.location),
              let last = f.textLineFragments.last else { return }
        let y = top + f.layoutFragmentFrame.minY + last.typographicBounds.maxY + NoteMetrics.belowTitle
        let rect = CGRect(x: x, y: y, width: width, height: max(1, text.tagsHeight))
        if bar.frame != rect { bar.frame = rect }
        if bar.superview == nil { textView.addSubview(bar) }
    }

    // MARK: Blocks

    /// Where a block's attachment character is.
    func location(of attachment: NoteBlockAttachment) -> Int? {
        var found: Int?
        storage.enumerateAttribute(.attachment, in: NSRange(location: 0, length: storage.length)) { v, r, stop in
            if v as AnyObject === attachment {
                found = r.location
                stop.pointee = true
            }
        }
        return found
    }

    /// The line index of a block's attachment.
    private func index(of attachment: NoteBlockAttachment) -> Int? {
        guard let at = location(of: attachment) else { return nil }
        let p = paragraph(at: at)
        return p >= 1 ? p - 1 : nil
    }

    /// Lays each block's view over its attachment's place, for the
    /// paragraphs TextKit has laid out; views of blocks no longer there
    /// go. Run after every layout pass, so scrolling and edits follow.
    func placeBlocks() {
        guard let lm = textView.textLayoutManager else { return }
        #if os(iOS)
        let origin = CGPoint(x: textView.textContainerInset.left, y: textView.textContainerInset.top)
        #else
        let origin = textView.textContainerOrigin
        var groups: [NSView] = tagBar.map { text.tagsHeight > 0 ? [$0.view] : [] } ?? []
        #endif
        #if os(iOS)
        let container: NSTextContainer? = textView.textContainer
        #else
        let container = textView.textContainer
        #endif
        let padding = container?.lineFragmentPadding ?? 0
        if let width = container?.size.width, width > 40 {
            placeTagBar(lm, x: origin.x + padding, top: origin.y, width: width - padding * 2)
        }
        var seen = Set<ObjectIdentifier>()
        lm.enumerateTextLayoutFragments(from: lm.documentRange.location, options: []) { f in
            guard let p = f.textElement as? NSTextParagraph, p.attributedString.length > 0,
                  let a = p.attributedString.attribute(.attachment, at: 0, effectiveRange: nil) as? NoteBlockAttachment
            else { return true }
            let id = ObjectIdentifier(a)
            seen.insert(id)
            let frame = f.layoutFragmentFrame
            let top = f.textLineFragments.first?.typographicBounds.minY ?? 0
            let width = max(40, (container?.size.width ?? frame.width) - padding * 2)
            let rect = CGRect(x: origin.x + padding, y: origin.y + frame.minY + top, width: width,
                              height: height(for: a, width: width))
            let block = blockViews[id] ?? makeBlockView(a)
            blockViews[id] = block
            if block.view.frame != rect { block.view.frame = rect }
            #if os(macOS)
            if a.line.kind == .table { groups.append(block.view) }
            #endif
            return true
        }
        for (id, block) in blockViews where !seen.contains(id) {
            block.view.removeFromSuperview()
            blockViews[id] = nil
        }
        #if os(macOS)
        scrollView.groups = groups
        #endif
    }

    /// A block's SwiftUI view hosted over the text.
    private func makeBlockView(_ a: NoteBlockAttachment) -> BlockView {
        let root = view(for: a)
        #if os(iOS)
        let host = UIHostingController(rootView: root)
        host.view.backgroundColor = .clear
        textView.addSubview(host.view)
        return BlockView(view: host.view, host: host)
        #else
        let host = NSHostingView(rootView: root)
        if a.line.kind == .table {
            let table = group(host, label: "Table", identifier: "note.block.table")
            textView.addSubview(table)
            return BlockView(view: table, host: host)
        }
        textView.addSubview(host)
        return BlockView(view: host, host: host)
        #endif
    }

    #if os(macOS)
    /// SwiftUI controls laid over the text, inside one named AppKit group
    /// that is reachable beside it (NoteScrollView.groups). TextKit still
    /// positions and clips the whole.
    private func group(_ host: NSView, label: String, identifier: String) -> NSView {
        let group = NSView(frame: host.frame)
        host.frame = group.bounds
        host.autoresizingMask = [.width, .height]
        group.addSubview(host)
        group.setAccessibilityElement(true)
        group.setAccessibilityRole(.group)
        group.setAccessibilityParent(scrollView)
        group.setAccessibilityLabel(label)
        group.setAccessibilityIdentifier(identifier)
        return group
    }
    #endif

    /// A drawing was saved: its block reads it again.
    func inkSaved(_ src: String) {
        inkVersions[src, default: 0] += 1
    }

    /// A table's cells changed in its own view: the line goes to the
    /// session; the view already shows it. Rows or columns added change
    /// its height.
    func tableChanged(_ attachment: NoteBlockAttachment, _ line: NoteLine, resized: Bool) {
        guard let i = index(of: attachment) else { return }
        attachment.line = line
        boxes[i] = LineBox(line, marker: nil)
        let b = start(of: i + 1)
        applying = true
        storage.addAttribute(.noteLine, value: boxes[i], range: NSRange(location: b, length: min(2, storage.length - b)))
        applying = false
        if let fix = session.replace(i, with: line) { write([fix]) }
        if resized { self.resized(attachment) }
    }

    /// A table removed as a whole (its last row or column went).
    func removeBlock(_ attachment: NoteBlockAttachment) {
        guard let i = index(of: attachment) else { return }
        replaceLines(at: i, remove: 1, insert: [])
    }
}

extension NSRange {
    /// Just after this range, or 0 when nothing was found.
    var upperBoundOrZero: Int { location == NSNotFound ? 0 : upperBound }
}

// MARK: Delegates

extension NoteEditorController: @preconcurrency NSTextStorageDelegate {
    func textStorage(_ textStorage: NSTextStorage, didProcessEditing editedMask: NoteEditActions,
                     range editedRange: NSRange, changeInLength delta: Int) {
        processed(editedMask, editedRange)
    }
}

extension NoteEditorController: @preconcurrency NSTextLayoutManagerDelegate {
    func textLayoutManager(_ textLayoutManager: NSTextLayoutManager, textLayoutFragmentFor location: any NSTextLocation,
                           in textElement: NSTextElement) -> NSTextLayoutFragment {
        let f = NoteLineFragment(textElement: textElement, range: textElement.elementRange)
        f.ink = ink
        return f
    }
}

#if os(iOS)
extension NoteEditorController: UITextViewDelegate, UIGestureRecognizerDelegate {
    func textView(_ textView: UITextView, shouldChangeTextIn range: NSRange, replacementText text: String) -> Bool {
        shouldChange(range, text)
    }

    func textViewDidChange(_ textView: UITextView) {
        afterEdit()
    }

    /// The edit menu gains Paste and Match Style after Paste, while
    /// there is text to paste: the system leaves its own out of a view
    /// that holds no styles to match, and a command for it was not
    /// shown either, so it is an action of the editor's own. (Asked for
    /// outside the system's Paste, iOS may ask the person once whether
    /// Hearth may read what another app copied.)
    func textView(_ textView: UITextView, editMenuForTextIn range: NSRange,
                  suggestedActions: [UIMenuElement]) -> UIMenu? {
        guard session.canEdit, UIPasteboard.general.hasStrings else { return nil }
        let plain = UIAction(title: "Paste and Match Style") { [weak self] _ in
            _ = self?.pasteClipboard(plain: true)
        }
        // Right after Paste, in the system's own group (at the menu's
        // end it lies behind the bar's arrow).
        var placed = false
        var items = suggestedActions.map { element -> UIMenuElement in
            guard let group = element as? UIMenu, group.identifier == .standardEdit else { return element }
            var children = group.children
            let paste = children.firstIndex { ($0 as? UICommand)?.action == #selector(UIResponderStandardEditActions.paste(_:)) }
            children.insert(plain, at: paste.map { $0 + 1 } ?? children.count)
            placed = true
            return group.replacingChildren(children)
        }
        if !placed { items.insert(plain, at: 0) }
        return UIMenu(children: items)
    }

    func textViewDidChangeSelection(_ textView: UITextView) {
        caretMoved()
    }

    func textViewDidBeginEditing(_ textView: UITextView) {
        editing = true
    }

    func textViewDidEndEditing(_ textView: UITextView) {
        editing = false
        // Done with the panel up: the keyboard is the next one again.
        if formatOpen {
            formatOpen = false
            textView.inputView = nil
            formatHost = nil
        }
    }

    /// The tap is the checkbox's only on a checkbox; elsewhere the text
    /// view's own taps place the caret.
    func gestureRecognizerShouldBegin(_ g: UIGestureRecognizer) -> Bool {
        checkbox(at: g.location(in: textView)) != nil
    }

    func gestureRecognizer(_ g: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool {
        false
    }
}
#else
extension NoteEditorController: NSTextViewDelegate, NSGestureRecognizerDelegate {
    func textView(_ textView: NSTextView, shouldChangeTextIn range: NSRange, replacementString text: String?) -> Bool {
        guard let text else { return true }
        return shouldChange(range, text)
    }

    func textDidChange(_ notification: Notification) {
        afterEdit()
    }

    func textViewDidChangeSelection(_ notification: Notification) {
        caretMoved()
    }

    func textDidBeginEditing(_ notification: Notification) {
        editing = true
    }

    func textDidEndEditing(_ notification: Notification) {
        editing = false
    }

    func gestureRecognizerShouldBegin(_ g: NSGestureRecognizer) -> Bool {
        checkbox(at: g.location(in: textView)) != nil
    }
}
#endif

/// A block's view over the text, and what keeps it alive.
struct BlockView {
    let view: PlatformView
    let host: AnyObject
}
