// A book open in the reader: the file as the core keeps it, where the page
// opens, the place saved as one reads (on the device at once, to Hearth a
// moment later), the contents and the highlights as quotes the drawn page
// finds. The page itself (Readium's EPUB navigator) is the platform's; it
// speaks to this model in Readium's terms (a reading-order index, a
// progression and the words of the first element shown), and the model
// turns them into Hearth's chapter and offset, so the web and the apps
// continue each other.

import Foundation
import HearthCore
import Observation

/// Where the drawn page opens or goes: a page of the reading order, how
/// far into it, and the words to find there when known (the place's own
/// words beat a progression, which moves with the text size).
public struct ReaderLocation: Equatable, Sendable {
    /// The page in the EPUB reader's reading order (the linear chapters).
    public let readingIndex: Int
    /// How far into it, 0 to 1.
    public let progression: Double
    /// The words at the place and their surroundings.
    public let quote: TextQuote?
    /// An anchor in the chapter's own file (a contents entry's), or nil.
    public let fragment: String?

    public init(readingIndex: Int, progression: Double, quote: TextQuote?, fragment: String? = nil) {
        self.readingIndex = readingIndex
        self.progression = progression
        self.quote = quote
        self.fragment = fragment
    }
}

/// Where read aloud starts: Hearth's chapter and the offset of the first
/// words on screen in its text. A named type, not a tuple: it compares
/// in tests and reads plainly where it is used.
public struct AloudStart: Equatable, Sendable {
    public let chapter: Int64
    public let offset: UInt32

    public init(chapter: Int64, offset: UInt32) {
        self.chapter = chapter
        self.offset = offset
    }
}

/// Where an open or a jump first drew, against where it was to go: the
/// start of the place's words, the first words shown, and whether they
/// agree. Test builds log the words (ReaderScreen); the budgets only
/// whether it landed.
public struct ReaderLanding: Equatable, Sendable {
    /// "open" or "jump".
    public let what: String
    /// The start of the place's words (empty: no words to find).
    public let wanted: String
    /// The first words shown.
    public let shown: String
    public let atPlace: Bool

    /// How much of the place's words an open compares.
    static let compared = 24

    /// Whether `shown` (the first element on screen, often a whole
    /// paragraph) starts at the place whose words are `quote`: the
    /// shown words hold the start of the place's, up to as many
    /// characters as either has. A place's quote runs past its element
    /// (a line's worth, from Hearth's text of the chapter), so a short
    /// first element, a heading such as "Two: The Lamp", holds only its
    /// own part of it ("Two: The Lamp\nOn the third…"). White space is
    /// compared loosely: the page and Hearth's text break lines apart.
    static func starts(_ shown: String, at quote: String) -> Bool {
        let want = loose(quote)
        guard !want.isEmpty else { return true }
        let seen = loose(shown)
        guard !seen.isEmpty else { return false }
        return seen.contains(want.prefix(min(compared, seen.count)))
    }

    /// Runs of white space as one space, none at the ends.
    public static func loose(_ s: String) -> String {
        s.split(whereSeparator: \.isWhitespace).joined(separator: " ")
    }
}

/// A highlight with the words the drawn page finds it by.
public struct ReaderMarkQuote: Equatable, Sendable {
    public let mark: BookMark
    public let readingIndex: Int
    public let quote: TextQuote
}

/// One book in the reader.
@MainActor
@Observable
public final class ReaderModel {
    public let fileId: Int64
    /// The file as kept on the device, then as Hearth answered.
    public private(set) var book: ReaderBook?
    /// Where the page opens: set once, when the book is known.
    public private(set) var opening: ReaderLocation?
    /// A failure to open, in the core's words.
    public private(set) var failed: String?
    /// How far through the book, 0 to 100.
    public private(set) var percent: Double = 0
    /// The chapter shown (Hearth's).
    public private(set) var chapter: Int64?
    /// How far into it, 0 to 1.
    public private(set) var progression: Double = 0
    /// The first words shown (the place saved; the UI tests read it).
    public private(set) var words: String = ""
    /// The highlights the page draws, as quotes; read again as chapters'
    /// text reaches the device.
    public private(set) var marks: [ReaderMarkQuote] = []
    /// A short message about something that failed, shown once.
    public var notice: String?
    /// A place the page is to go to that it did not open at: Hearth's
    /// newer place (read on another device) arriving after the kept copy
    /// was drawn, before one moved. The view goes there and clears it.
    public private(set) var moveTo: ReaderLocation?

    @ObservationIgnored private let core: any HearthProtocol
    @ObservationIgnored private let budgets: Budgets
    /// How long a place waits for the next move before it is saved.
    @ObservationIgnored private let saveDelay: Duration
    @ObservationIgnored private let sleep: @Sendable (Duration) async throws -> Void
    /// The words before the first ones shown (for finding them again).
    @ObservationIgnored private var before: String = ""
    /// The place waiting to be saved.
    @ObservationIgnored private(set) var saving: Task<Void, Never>?
    /// Asked for at open, ended by the first page drawn.
    @ObservationIgnored private var openedAt: ContinuousClock.Instant? = ContinuousClock.now
    /// A contents entry chosen, ended by its page drawn.
    @ObservationIgnored private var jumpedAt: ContinuousClock.Instant?
    /// Hearth was asked for the book this session.
    @ObservationIgnored private var refreshed = false
    /// The page was moved after its first drawing (by the person or a
    /// jump): Hearth's later answer then no longer moves it.
    @ObservationIgnored private var movedByReader = false
    /// The first drawing was measured and its place is yet to come.
    @ObservationIgnored private var firstPending = false
    /// The chapters whose text was asked onto the device this session.
    @ObservationIgnored private var readied: Set<Int64> = []
    /// The page a jump goes to, until its first drawing is checked.
    @ObservationIgnored private var jumpTarget: Int?
    /// The jump was drawn: its place is checked with the page's words.
    @ObservationIgnored private var jumpPending = false
    /// The first words of the chapter a jump goes to, read from its text
    /// while the page moves (never waited for by the jump itself); none
    /// for an entry that goes to a place inside its chapter, whose words
    /// are not known here.
    @ObservationIgnored private var jumpWords: Task<String, Never>?
    /// The last jump's landing being checked (it waits for the chapter's
    /// words); the tests await it.
    @ObservationIgnored private(set) var landing: Task<Void, Never>?
    /// Told each open's and jump's landing (test builds log the words).
    @ObservationIgnored public var landed: ((ReaderLanding) -> Void)?

    /// `saveDelay`: the pause after the last move before the place is
    /// saved (800 ms: a page turned through quickly saves once).
    public init(core: any HearthProtocol, fileId: Int64, budgets: Budgets, saveDelay: Duration = .milliseconds(800),
                sleep: @escaping @Sendable (Duration) async throws -> Void = ReaderModel.pause) {
        self.core = core
        self.fileId = fileId
        self.budgets = budgets
        self.saveDelay = saveDelay
        self.sleep = sleep
    }

    /// The book's title, as the bar shows it.
    public var title: String { book?.title ?? "" }

    /// The contents, flattened (an entry's depth indents it).
    public var contents: [BookTocEntry] { book?.toc ?? [] }

    /// Opens the book: the kept copy at once when there is one (the first
    /// page needs no network), else Hearth's. ``refresh()`` then asks
    /// Hearth for the rest.
    public func open() async {
        if let kept = try? core.readerBookKept(fileId: fileId) {
            await show(kept)
            return
        }
        do {
            await show(try await core.readerOpen(fileId: fileId))
            refreshed = true
        } catch {
            failed = CoreErrors.message(error)
        }
    }

    /// Hearth's copy after the kept one was drawn: the contents and
    /// highlights refreshed, and Hearth's place gone to when it is newer
    /// (read on another device) and the page was not moved meanwhile.
    public func refresh() async {
        guard !refreshed, let kept = book else { return }
        refreshed = true
        do {
            let fresh = try await core.readerOpen(fileId: fileId)
            book = fresh
            readMarks()
            if !movedByReader, fresh.place != kept.place {
                percent = fresh.percent
                moveTo = await location(of: fresh)
            }
        } catch {
            // Offline: the kept copy is what there is.
        }
    }

    /// The book known: where its page opens.
    private func show(_ b: ReaderBook) async {
        book = b
        percent = b.percent
        opening = await location(of: b)
        readMarks()
    }

    /// The kept place as the page's location: the chapter's page, how far
    /// into it, and its first words (read from the chapter's text, on the
    /// device or from Hearth).
    private func location(of b: ReaderBook) async -> ReaderLocation {
        guard case .epub(let ch, _, let at, let offset) = b.place, let index = shownIndex(of: ch, in: b) else {
            return ReaderLocation(readingIndex: 0, progression: 0, quote: nil)
        }
        var quote: TextQuote?
        if let offset {
            quote = try? await core.readerPlaceQuote(fileId: fileId, chapter: ch, offset: offset)
        }
        // A place in a chapter read apart (not linear) opens at the next
        // linear one, which the page can show.
        let same = b.chapters[Int(ch)].readingIndex != nil
        return ReaderLocation(readingIndex: index, progression: same ? at : 0, quote: same ? quote : nil)
    }

    /// The reading-order page that shows `chapter`: its own, or the next
    /// linear chapter's when it is read apart.
    private func shownIndex(of chapter: Int64, in b: ReaderBook) -> Int? {
        guard chapter >= 0, Int(chapter) < b.chapters.count else { return nil }
        return b.chapters[Int(chapter)...].lazy.compactMap(\.readingIndex).first.map(Int.init)
    }

    /// Hearth's chapter shown on a reading-order page.
    public func chapter(forReadingIndex index: Int) -> Int64? {
        book?.chapters.firstIndex { $0.readingIndex.map(Int.init) == index }.map(Int64.init)
    }

    /// A contents entry's location, or nil for a chapter the page cannot
    /// show (read apart). Starts the chapter jump's budget.
    public func location(of entry: BookTocEntry) -> ReaderLocation? {
        guard let b = book, entry.chapter >= 0, Int(entry.chapter) < b.chapters.count,
              let index = b.chapters[Int(entry.chapter)].readingIndex else { return nil }
        jumpedAt = ContinuousClock.now
        jumpTarget = Int(index)
        let chapter = entry.chapter
        jumpWords = entry.fragment.isEmpty ? Task { await self.firstWords(of: chapter) } : nil
        movedByReader = true
        return ReaderLocation(readingIndex: Int(index), progression: 0, quote: nil,
                              fragment: entry.fragment.isEmpty ? nil : entry.fragment)
    }

    /// A chapter's first words, from its text (on the device, or read
    /// from Hearth); empty when it cannot be read. A method of its own,
    /// as ``saveAfterPause`` is.
    private func firstWords(of chapter: Int64) async -> String {
        (try? await core.readerPlaceQuote(fileId: fileId, chapter: chapter, offset: 0))?.highlight ?? ""
    }

    /// The page came to a place (drawn first, turned, jumped to) and
    /// answered with its first words: ends the open's or a jump's budget.
    /// Ended here, with the words read (``moved``), not when Readium
    /// first tells a location: at a chapter's start it tells the place
    /// it was asked for before the chapter is loaded, and the words came
    /// half a second later (iPhone budgets: 120 ms opens, not at place).
    func drawn() {
        let now = ContinuousClock.now
        if let t = openedAt {
            openedAt = nil
            firstPending = true
            budgets.bookOpened(in: now - t)
        } else if let t = jumpedAt {
            jumpedAt = nil
            jumpPending = true
            budgets.chapterJumped(in: now - t)
        }
    }

    /// A step of the open or of a jump reached (the book read, its
    /// publication, the navigator made, Readium's move done): logged with
    /// the time since its start, so the budgets show where the time goes.
    /// Nothing once the page is drawn.
    public func step(_ name: String) {
        let now = ContinuousClock.now
        if let t = openedAt {
            budgets.readerStep("open-\(name)", in: now - t)
        } else if let t = jumpedAt {
            budgets.readerStep("jump-\(name)", in: now - t)
        }
    }

    /// The page moved (or was first drawn): `words` are the first element's
    /// shown, `before` what precedes them. Saved after ``saveDelay`` with
    /// no further move.
    public func moved(readingIndex: Int, progression: Double, words: String?, before: String?) {
        drawn()
        // The first drawing is the place opened at, not a move: saving it
        // could put an older place over one Hearth has from elsewhere.
        let first = firstPending
        firstPending = false
        checkLanding(first: first, readingIndex: readingIndex, words: words)
        guard let ch = chapter(forReadingIndex: readingIndex) else { return }
        chapter = ch
        self.progression = min(max(progression, 0), 1)
        self.words = words ?? ""
        self.before = before ?? ""
        ready(ch)
        if first { return }
        movedByReader = true
        saving?.cancel()
        saving = Task { await self.saveAfterPause() }
    }

    /// Waits the pause, then saves; a pause cut short (a newer move, a
    /// flush) saves nothing here. A method of its own, not written out in
    /// the task's closure: the closure form (the pause called through a
    /// captured copy, then the save) aborted the Mac tests in
    /// swift_task_dealloc ("freed pointer was not the last allocation",
    /// Swift 6.3), with the real core and with the fake one. The same
    /// steps inside an async method pass (ContactsSetup.watchInstall).
    private func saveAfterPause() async {
        do { try await sleep(saveDelay) } catch { return }
        await save()
    }

    /// The first drawing of an open or a jump, checked against where it
    /// was to go: an open at the place's words (the first element shown
    /// holds them) on its page, a jump on its chapter's page at the
    /// chapter's first words. Logged with the budgets, so a quick open
    /// that lands elsewhere does not pass.
    private func checkLanding(first: Bool, readingIndex: Int, words: String?) {
        let shown = words ?? ""
        if first, let opening {
            let want = opening.quote?.highlight ?? ""
            let ok = readingIndex == opening.readingIndex && ReaderLanding.starts(shown, at: want)
            land(ReaderLanding(what: "open", wanted: String(ReaderLanding.loose(want).prefix(ReaderLanding.compared)),
                               shown: shown, atPlace: ok))
        }
        if jumpPending, let target = jumpTarget {
            jumpPending = false
            jumpTarget = nil
            let words = jumpWords
            jumpWords = nil
            let onPage = readingIndex == target
            landing = Task { await self.landJump(onPage: onPage, shown: shown, words: words) }
        }
    }

    /// A jump's landing, once its chapter's first words are read: on its
    /// page, and (the words known) the first words shown are theirs. Once
    /// the jump compared its page alone and logged no words to check.
    private func landJump(onPage: Bool, shown: String, words: Task<String, Never>?) async {
        let want = await words?.value ?? ""
        land(ReaderLanding(what: "jump", wanted: String(ReaderLanding.loose(want).prefix(ReaderLanding.compared)),
                           shown: shown, atPlace: onPage && ReaderLanding.starts(shown, at: want)))
    }

    /// A landing to the budgets, and to the test builds' log.
    private func land(_ l: ReaderLanding) {
        budgets.readerLanded(l.what, atPlace: l.atPlace)
        landed?(l)
    }

    /// The pause before a save: none for a zero delay, otherwise the
    /// nanosecond sleep (no clock to choose, nothing generic).
    public nonisolated static func pause(_ delay: Duration) async throws {
        guard delay > .zero else { return }
        let (seconds, attoseconds) = delay.components
        try await Task.sleep(nanoseconds: UInt64(seconds) * 1_000_000_000 + UInt64(attoseconds / 1_000_000_000))
    }

    /// Saves the place now (the reader closing, the app going to the
    /// background), without waiting for the pause.
    public func flush() async {
        guard let s = saving else { return }
        s.cancel()
        saving = nil
        await save()
    }

    /// The place shown, saved on the device, then sent to Hearth (offline,
    /// it waits for the next send).
    private func save() async {
        guard let ch = chapter else { return }
        do {
            percent = try core.readerSaveEpubPlace(fileId: fileId, chapter: ch, at: progression,
                                                   words: words.isEmpty ? nil : words)
            try await core.readerSendPlaces()
        } catch CoreError.Offline {
            // Kept on the device; sent with the next refresh.
        } catch {
            notice = CoreErrors.message(error)
        }
    }

    /// Where read aloud starts: the chapter shown and the offset of its
    /// first words on screen (the core's estimate from the place's share
    /// of the chapter when the page's words are not found in its text).
    /// The chapter's text is read onto the device first.
    public func aloudStart() async -> AloudStart? {
        guard let ch = chapter else { return nil }
        do {
            try await core.readerChapterReady(fileId: fileId, chapter: ch)
            guard let offset = try core.readerLocate(fileId: fileId, chapter: ch, before: before, words: words,
                                                     at: progression) else { return nil }
            return AloudStart(chapter: ch, offset: offset)
        } catch {
            notice = CoreErrors.message(error)
            return nil
        }
    }

    /// The reading-order page of Hearth's chapter, when it has one.
    public func readingIndex(of chapter: Int64) -> Int? {
        guard let b = book, chapter >= 0, Int(chapter) < b.chapters.count else { return nil }
        return b.chapters[Int(chapter)].readingIndex.map(Int.init)
    }

    /// The text of the chapter shown and the next one onto the device, so
    /// places, highlights and read aloud work offline and at once.
    private func ready(_ ch: Int64) {
        guard let b = book else { return }
        let next = b.chapters.indices.first { $0 > Int(ch) && b.chapters[$0].linear }.map(Int64.init)
        let wanted = [ch, next].compactMap { $0 }.filter { !readied.contains($0) }
        guard !wanted.isEmpty else { return }
        readied.formUnion(wanted)
        Task {
            for c in wanted { try? await core.readerChapterReady(fileId: fileId, chapter: c) }
            readMarks()
        }
    }

    /// The highlights whose chapter's text is on the device, as quotes.
    private func readMarks() {
        guard let b = book else { return }
        marks = b.marks.compactMap { m in
            guard let index = readingIndex(of: m.chapter),
                  let q = try? core.readerQuote(fileId: fileId, chapter: m.chapter, start: m.start, end: m.end)
            else { return nil }
            return ReaderMarkQuote(mark: m, readingIndex: index, quote: q)
        }
    }

    /// The page went to ``moveTo``.
    public func movedToSeen() {
        moveTo = nil
    }

    /// The notice was shown.
    public func noticeSeen() {
        notice = nil
    }
}
