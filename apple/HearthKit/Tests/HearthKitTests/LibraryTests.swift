// The Library's logic below the views: the shelf narrowed as the web's
// is, Continue reading, the rows' words, shelving; the reader's place
// (opened at the kept words, saved after a pause, never the first
// drawing); read aloud walking the core's pieces as the voice ends each;
// the speed setting's rate.

import Foundation
import HearthCore
@testable import HearthKit
import Testing

@MainActor
struct LibraryModelTests {
    private func model(_ core: FakeCore) -> LibraryModel {
        core.libraryShelves = [LibraryShelf(id: 1, name: "Stories", files: 1), LibraryShelf(id: 2, name: "Work", files: 1)]
        core.libraryBooks = [
            libraryBook(60, "Harbour Lights", author: "Ada Quay", percent: 20, readAt: 2_000, shelves: [1]),
            libraryBook(61, "Field Guide", kind: .pdf, shelves: [2]),
            libraryBook(62, "Finished", percent: 100, readAt: 3_000),
        ]
        let library = LibraryModel(core: core, budgets: budgets())
        library.reload()
        return library
    }

    /// An EPUB opens in the app's reader, a PDF on the PDF screen, and an
    /// audiobook (a kind with no reader here) in Hearth's web reader: it
    /// said "Update Hearth" though no newer build reads it.
    @Test func eachKindOpensWhereItCanBeRead() {
        #expect(libraryBook(60, "Harbour Lights").opening == .reader)
        #expect(libraryBook(61, "Field Guide", kind: .pdf).opening == .pdf)
        #expect(libraryBook(63, "Tale", kind: .other).opening == .web(path: "/reader/63"))
    }

    @Test func theShelfIsNarrowedByKindShelfAndWords() {
        let library = model(FakeCore())
        #expect(library.shown.map(\.fileId) == [60, 61, 62])
        library.kind = .pdfs
        #expect(library.shown.map(\.fileId) == [61])
        library.kind = .books
        #expect(library.shown.map(\.fileId) == [60, 62])
        library.kind = .all
        library.shelf = 1
        #expect(library.shown.map(\.fileId) == [60])
        library.shelf = nil
        // Every word, in the title, author, file name or a shelf's name,
        // accents and case aside.
        library.query = "quáy harbour"
        #expect(library.shown.map(\.fileId) == [60])
        library.query = "work"
        #expect(library.shown.map(\.fileId) == [61])
        library.query = "nothing like it"
        #expect(library.isEmpty)
        #expect(library.emptyText == "No results")
    }

    @Test func continueReadingIsTheUnfinishedReadOnTheWholeLibraryOnly() {
        let library = model(FakeCore())
        #expect(library.continueReading.map(\.fileId) == [60])
        library.query = "harbour"
        #expect(library.continueReading.isEmpty)
        library.query = ""
        library.shelf = 1
        #expect(library.continueReading.isEmpty)
    }

    @Test func theEmptyShelfSaysWhatIsMissing() {
        let core = FakeCore()
        let library = LibraryModel(core: core, budgets: budgets())
        // Nothing read before the shelf is shown.
        #expect(!library.isEmpty)
        library.reload()
        #expect(library.isEmpty)
        #expect(library.emptyText == "Nothing read yet")
        library.kind = .pdfs
        #expect(library.emptyText == "No PDFs read yet")
        core.libraryListed = false
        library.reload()
        // Never read on this device: not "empty" (the first refresh comes).
        #expect(!library.isEmpty)
    }

    @Test func aRowReadsAsTheWebsDoes() {
        let format = LibraryFormat(locale: Locale(identifier: "en_US"), calendar: Calendar(identifier: .gregorian))
        let now = Date(timeIntervalSince1970: 1_000_000)
        var b = libraryBook(60, "Harbour Lights", percent: 41.6, readAt: 1_000_000_000 - 20_000)
        b.marks = 3
        #expect(format.subline(b, now: now) == "Book · 42% · Just now · 3 highlights")
        b.marks = 1
        b.kind = .pdf
        b.openedAtMs = 0
        #expect(format.subline(b, now: now) == "PDF · 42% · Never · 1 highlight")
        #expect(format.ago(ms: 1_000_000_000 - 7_200_000, now: now) == "2 hours ago")
    }

    @Test func shelvingRemovingAndKeepingGoThroughTheCore() async {
        let core = FakeCore()
        let library = model(core)
        let book = library.books[0]
        await library.shelve(book, on: library.shelves[1], true)
        #expect(library.books[0].shelves == [1, 2])
        #expect(library.shelfNames(of: library.books[0]) == ["Stories", "Work"])
        await library.addShelf("  Later ", putting: book)
        #expect(core.calls.suffix(2) == ["shelf add Later", "shelve 3 60 true"])
        await library.keepOffline(book, true)
        #expect(library.offline == [60])
        await library.remove(book)
        #expect(!library.books.contains { $0.fileId == 60 })
        // A shelf chosen and then removed: the list goes back to all.
        library.shelf = 2
        await library.deleteShelf(library.shelves[1])
        #expect(library.shelf == nil)
    }

    @Test func aFailedChangeIsToldOnce() async {
        let core = FakeCore()
        let library = model(core)
        core.changeAnswer = .failure(.Offline)
        await library.remove(library.books[0])
        #expect(library.notice == "Not connected")
        #expect(library.books.count == 3)
    }

    @Test func addBooksOpensOnlyBooksAndPdfs() async {
        let core = FakeCore()
        let library = model(core)
        await library.add(entry("/Docs/notes.txt", id: 5))
        var pdf = entry("/Docs/Guide.pdf", id: 6)
        pdf.mime = "application/pdf"
        await library.add(pdf)
        #expect(core.calls.filter { $0.hasPrefix("open") } == ["open 6"])
    }

    /// Read on a PDF (its file menu, the PDF screen): the Library knows
    /// whether it holds the file, so the action shows as done.
    @Test func theLibrarySaysWhetherItHoldsAFile() {
        let library = model(FakeCore())
        #expect(library.holds(entry("/Field Guide.pdf", id: 61)))
        #expect(!library.holds(entry("/Letter.pdf", id: 99)))
    }

    @Test func theShelfsFirstRowsAreMeasuredOnce() async {
        let seen = Box<[BudgetMeasurement]>([])
        let core = FakeCore()
        core.libraryBooks = [libraryBook(60, "Harbour Lights")]
        let library = LibraryModel(core: core, budgets: budgets(seen))
        await library.appeared()
        library.rowsShown()
        await library.refresh()
        library.rowsShown()
        #expect(seen.value.count == 1)
        guard case .libraryShelf(let n, _) = seen.value.first else {
            Issue.record("no shelf measurement")
            return
        }
        #expect(n == 1)
    }
}

/// A book of four chapters as the stand-in's: a title page, chapter one,
/// a note read apart (not linear), chapter two.
func harbour(place: BookPlace) -> ReaderBook {
    ReaderBook(fileId: 60, path: "/Documents/Books/Harbour Lights.epub", kind: .epub, title: "Harbour Lights",
               author: "Ada Quay", language: "en",
               chapters: [
                   BookChapter(title: "Harbour Lights", weight: 100, linear: true, readingIndex: 0),
                   BookChapter(title: "One: The Quay", weight: 1000, linear: true, readingIndex: 1),
                   BookChapter(title: "A note on the harbour", weight: 200, linear: false, readingIndex: nil),
                   BookChapter(title: "Two: The Lamp", weight: 1000, linear: true, readingIndex: 2),
               ],
               toc: [
                   BookTocEntry(title: "One: The Quay", chapter: 1, fragment: "", depth: 0),
                   BookTocEntry(title: "A note", chapter: 2, fragment: "", depth: 1),
                   BookTocEntry(title: "Two: The Lamp", chapter: 3, fragment: "lamp", depth: 0),
               ],
               place: place, percent: 20,
               marks: [BookMark(id: 9, chapter: 3, start: 40, end: 52, color: "yellow", style: "highlight", note: "")])
}

@MainActor
struct ReaderModelTests {
    /// A model whose saves wait for nothing; the tests await `saving`.
    private func reader(_ core: FakeCore, _ seen: Box<[BudgetMeasurement]> = Box([])) -> ReaderModel {
        ReaderModel(core: core, fileId: 60, budgets: budgets(seen), saveDelay: .zero, sleep: { _ in })
    }

    @Test func itOpensAtTheKeptWordsWithoutWaitingForHearth() async {
        let core = FakeCore()
        core.keptBook = harbour(place: .epub(chapter: 1, readingIndex: 1, at: 0.4, offset: 120))
        core.placeQuote = TextQuote(before: "water. ", highlight: "She stood and watched it", after: " for a long")
        let r = reader(core)
        await r.open()
        #expect(r.opening == ReaderLocation(readingIndex: 1, progression: 0.4, quote: core.placeQuote))
        #expect(r.title == "Harbour Lights")
        // The highlight in chapter two, found on the page by its words.
        #expect(r.marks.map(\.readingIndex) == [2])
        #expect(r.marks.first?.quote.highlight == "mark 40")
    }

    @Test func neverOpenedHereItWaitsForHearth() async {
        let core = FakeCore()
        core.openAnswer = .success(harbour(place: .start))
        let r = reader(core)
        await r.open()
        #expect(r.opening == ReaderLocation(readingIndex: 0, progression: 0, quote: nil))
        core.openAnswer = .failure(.Offline)
        let offline = reader(core)
        await offline.open()
        #expect(offline.opening == nil)
        #expect(offline.failed == "Not connected")
    }

    @Test func aPlaceInANoteReadApartOpensAtTheNextChapter() async {
        let core = FakeCore()
        core.keptBook = harbour(place: .epub(chapter: 2, readingIndex: nil, at: 0.5, offset: 10))
        let r = reader(core)
        await r.open()
        #expect(r.opening == ReaderLocation(readingIndex: 2, progression: 0, quote: nil))
    }

    @Test func hearthsNewerPlaceMovesAnUntouchedPage() async {
        let core = FakeCore()
        core.keptBook = harbour(place: .epub(chapter: 1, readingIndex: 1, at: 0.4, offset: nil))
        core.openAnswer = .success(harbour(place: .epub(chapter: 3, readingIndex: 2, at: 0.1, offset: nil)))
        let r = reader(core)
        await r.open()
        #expect(r.opening?.readingIndex == 1)
        #expect(r.moveTo == nil)
        await r.refresh()
        #expect(r.moveTo == ReaderLocation(readingIndex: 2, progression: 0.1, quote: nil))
    }

    @Test func theFirstDrawingIsNotSavedButAMoveIs() async {
        let seen = Box<[BudgetMeasurement]>([])
        let core = FakeCore()
        core.keptBook = harbour(place: .epub(chapter: 1, readingIndex: 1, at: 0.4, offset: nil))
        let r = reader(core, seen)
        await r.open()
        r.moved(readingIndex: 1, progression: 0.4, words: "She stood", before: "")
        #expect(r.saving == nil)
        #expect(r.words == "She stood")
        r.moved(readingIndex: 2, progression: 0.25, words: "The lamp", before: "")
        await r.saving?.value
        #expect(core.places.map(\.chapter) == [3])
        #expect(core.places.first?.words == "The lamp")
        #expect(r.percent == 50)
        #expect(core.calls.contains("send places"))
        guard case .bookOpen = seen.value.first else {
            Issue.record("no open measurement")
            return
        }
    }

    @Test func quickMovesSaveOnceAfterThePause() async {
        let core = FakeCore()
        core.keptBook = harbour(place: .start)
        // The pause never ends by itself here: each move cancels it.
        let r = ReaderModel(core: core, fileId: 60, budgets: budgets(), saveDelay: .seconds(60))
        await r.open()
        r.moved(readingIndex: 0, progression: 0, words: nil, before: nil)
        for i in 1...5 { r.moved(readingIndex: 1, progression: Double(i) / 10, words: "w\(i)", before: nil) }
        await r.flush()
        #expect(core.places.count == 1)
        #expect(core.places.first?.words == "w5")
        #expect(core.places.first?.at == 0.5)
    }

    /// The default pause run to its end (zero and a few milliseconds),
    /// then the save: the path the other tests stub with `sleep`.
    @Test(arguments: [Duration.zero, .milliseconds(5)])
    func theDefaultPauseEndsAndThePlaceIsSaved(delay: Duration) async {
        let core = FakeCore()
        core.keptBook = harbour(place: .start)
        let r = ReaderModel(core: core, fileId: 60, budgets: budgets(), saveDelay: delay)
        await r.open()
        r.moved(readingIndex: 0, progression: 0, words: nil, before: nil)
        r.moved(readingIndex: 1, progression: 0.5, words: "w", before: nil)
        await r.saving?.value
        #expect(core.places.count == 1)
        #expect(core.places.first?.at == 0.5)
        #expect(core.calls.contains("send places"))
    }

    @Test func aContentsEntryGoesToItsChapterAndIsMeasured() async {
        let seen = Box<[BudgetMeasurement]>([])
        let core = FakeCore()
        core.keptBook = harbour(place: .start)
        let r = reader(core, seen)
        await r.open()
        r.moved(readingIndex: 0, progression: 0, words: nil, before: nil)
        #expect(r.location(of: r.contents[1]) == nil)
        let to = r.location(of: r.contents[2])
        #expect(to == ReaderLocation(readingIndex: 2, progression: 0, quote: nil, fragment: "lamp"))
        r.moved(readingIndex: 2, progression: 0, words: nil, before: nil)
        #expect(seen.value.contains { if case .chapterJump = $0 { true } else { false } })
    }

    @Test func theOpenAndAJumpAreCheckedForWhereTheyLanded() async {
        let seen = Box<[BudgetMeasurement]>([])
        let core = FakeCore()
        core.keptBook = harbour(place: .epub(chapter: 1, readingIndex: 1, at: 0.4, offset: 120))
        core.placeQuote = TextQuote(before: "water. ", highlight: "She stood and watched it", after: " for a long")
        let r = reader(core, seen)
        await r.open()
        r.moved(readingIndex: 1, progression: 0.4, words: "She stood and watched it for a long time.", before: "")
        _ = r.location(of: r.contents[2])
        // The jump drew the wrong page: it does not count as landed.
        r.moved(readingIndex: 1, progression: 0.9, words: "Nothing did.", before: "")
        await r.landing?.value
        let landed = seen.value.compactMap { m -> String? in
            if case .readerLanded(let what, let ok) = m { "\(what) \(ok)" } else { nil }
        }
        #expect(landed == ["open true", "jump false"])
    }

    /// A jump to a chapter's start is checked by its words too: on the
    /// chapter's page but showing other words (the page still at the
    /// chapter's end, say) it has not landed; showing the chapter's first
    /// words it has, and the landing carries the words compared (before,
    /// a jump compared its page alone and its wanted words were empty).
    @Test func aJumpIsCheckedByItsChaptersFirstWords() async {
        let seen = Box<[BudgetMeasurement]>([])
        let core = FakeCore()
        core.keptBook = harbour(place: .start)
        core.placeQuote = TextQuote(before: "", highlight: "One: The Quay\nThe town woke before", after: " the sun")
        let r = reader(core, seen)
        let landings = Box<[ReaderLanding]>([])
        r.landed = { landings.value.append($0) }
        await r.open()
        r.moved(readingIndex: 0, progression: 0, words: nil, before: nil)
        landings.value = []
        _ = r.location(of: r.contents[0])
        r.moved(readingIndex: 1, progression: 0, words: "Nothing did.", before: "")
        await r.landing?.value
        _ = r.location(of: r.contents[0])
        r.moved(readingIndex: 1, progression: 0, words: "One: The Quay", before: "")
        await r.landing?.value
        #expect(landings.value == [
            ReaderLanding(what: "jump", wanted: "One: The Quay The town w", shown: "Nothing did.", atPlace: false),
            ReaderLanding(what: "jump", wanted: "One: The Quay The town w", shown: "One: The Quay", atPlace: true),
        ])
    }

    @Test func anOpenAwayFromThePlaceIsNotLanded() async {
        let seen = Box<[BudgetMeasurement]>([])
        let core = FakeCore()
        core.keptBook = harbour(place: .epub(chapter: 1, readingIndex: 1, at: 0.4, offset: 120))
        core.placeQuote = TextQuote(before: "water. ", highlight: "She stood and watched it", after: " for a long")
        let r = reader(core, seen)
        await r.open()
        r.moved(readingIndex: 1, progression: 0, words: "The town woke before the sun did.", before: "")
        #expect(seen.value.contains(.readerLanded("open", atPlace: false)))
    }

    /// A place at a chapter's heading: the page's first element is the
    /// heading alone, while the place's quote runs on into the next
    /// paragraph (Hearth's text joins them with a line break). It landed
    /// (before, the first 24 characters of the quote were looked for in
    /// the heading's 13, and the open counted as not at its place).
    @Test func anOpenAtAHeadingIsLanded() async {
        let seen = Box<[BudgetMeasurement]>([])
        let core = FakeCore()
        core.keptBook = harbour(place: .epub(chapter: 3, readingIndex: 2, at: 0, offset: 0))
        core.placeQuote = TextQuote(before: "", highlight: "Two: The Lamp\nOn the third night Nell brought", after: " her")
        let r = reader(core, seen)
        let landings = Box<[ReaderLanding]>([])
        r.landed = { landings.value.append($0) }
        await r.open()
        r.moved(readingIndex: 2, progression: 0, words: "Two: The Lamp", before: nil)
        #expect(seen.value.contains(.readerLanded("open", atPlace: true)))
        #expect(landings.value == [ReaderLanding(what: "open", wanted: "Two: The Lamp On the thi",
                                                 shown: "Two: The Lamp", atPlace: true)])
    }

    /// The words are compared from the place's start, loosely as to white
    /// space, and a page with no words shown is not at a place with some.
    @Test func landingComparesThePlacesStartWithTheWordsShown() {
        #expect(ReaderLanding.starts("She stood and watched it for a long time.", at: "She stood and  watched it\nfor a long"))
        #expect(ReaderLanding.starts("Two: The Lamp", at: "Two: The Lamp\nOn the third"))
        #expect(!ReaderLanding.starts("The town woke before the sun did.", at: "She stood and watched it"))
        #expect(!ReaderLanding.starts("", at: "She stood"))
        #expect(ReaderLanding.starts("Anything", at: ""))
    }

    @Test func readAloudStartsAtTheFirstWordsOnScreen() async {
        let core = FakeCore()
        core.keptBook = harbour(place: .start)
        let r = reader(core)
        await r.open()
        r.moved(readingIndex: 1, progression: 0.5, words: "She stood", before: "water. ")
        core.located = 321
        let found = await r.aloudStart()
        #expect(found == AloudStart(chapter: 1, offset: 321))
        #expect(core.calls.contains("ready 1"))
        #expect(core.calls.contains("locate 1 She stood 0.5"))
        // The chapter's text not on the device: nowhere to start. Awaited
        // outside #expect: an await inside the macro's expansion was the
        // suspect in quick's task-allocator abort ("freed pointer was not
        // the last allocation"), so no test here awaits inside one.
        core.located = nil
        let none = await r.aloudStart()
        #expect(none == nil)
    }
}

/// The system's voice in memory: what it was given and its state.
@MainActor
final class FakeSpeech: SpeechEngine {
    var finished: (@MainActor () -> Void)?
    private(set) var said: [String] = []
    private(set) var log: [String] = []
    var lastSettings: SpeechSettings?
    func speak(_ text: String, language: String, settings: SpeechSettings) {
        said.append(text)
        lastSettings = settings
    }
    func pause() { log.append("pause") }
    func resume() { log.append("resume") }
    func stop() { log.append("stop") }
    /// The voice reaches the end of what it was given.
    func end() { finished?() }
}

@MainActor
struct AloudTests {
    private let pieces = [
        piece(1, 0, "She stood and watched it for a long time."),
        piece(1, 42, "The flame did not flicker."),
        piece(3, 0, "Two: The Lamp"),
    ]

    private func waitFor(_ condition: () -> Bool) async {
        for _ in 0..<200 where !condition() { await Task.yield() }
    }

    @Test func itReadsPieceAfterPieceAsTheVoiceEndsEach() async {
        let speech = FakeSpeech()
        let run = FakeReadAloud(pieces: pieces)
        let aloud = AloudController(run: run, engine: speech, language: "en") { SpeechSettings(voice: "", speed: 1.5) }
        await aloud.start(chapter: 1, offset: 5)
        #expect(aloud.state == .playing)
        #expect(aloud.piece?.text == "She stood and watched it for a long time.")
        #expect(speech.lastSettings?.speed == 1.5)
        speech.end()
        await waitFor { speech.said.count == 2 }
        #expect(aloud.piece?.start == 42)
        speech.end()
        await waitFor { speech.said.count == 3 }
        // On into the next chapter, then the book ends.
        #expect(aloud.piece?.chapter == 3)
        speech.end()
        await waitFor { aloud.state == .stopped }
        #expect(aloud.piece == nil)
    }

    @Test func skippingAndPausing() async {
        let speech = FakeSpeech()
        let aloud = AloudController(run: FakeReadAloud(pieces: pieces), engine: speech, language: "en") {
            SpeechSettings(voice: "", speed: 1)
        }
        await aloud.start(chapter: 1, offset: 50)
        #expect(aloud.piece?.start == 42)
        await aloud.previous()
        #expect(aloud.piece?.start == 0)
        await aloud.next()
        #expect(aloud.piece?.start == 42)
        aloud.toggle()
        #expect(aloud.state == .paused)
        // A paused voice reporting an end does not move on.
        speech.end()
        for _ in 0..<20 { await Task.yield() }
        #expect(speech.said.count == 3)
        aloud.toggle()
        #expect(aloud.state == .playing)
        #expect(speech.log == ["pause", "resume"])
        aloud.stop()
        #expect(!aloud.isActive)
    }

    @Test func anEndOfAPieceSkippedPastIsIgnored() async {
        let speech = FakeSpeech()
        let aloud = AloudController(run: FakeReadAloud(pieces: pieces), engine: speech, language: "en") {
            SpeechSettings(voice: "", speed: 1)
        }
        await aloud.start(chapter: 1, offset: 0)
        // The voice ends the first piece just as the person skips: one step.
        speech.end()
        await aloud.next()
        for _ in 0..<50 { await Task.yield() }
        #expect(aloud.piece?.start == 42)
    }

    @Test func aFailureStopsAndIsTold() async {
        let run = FakeReadAloud(pieces: pieces)
        run.failure = .Offline
        let aloud = AloudController(run: run, engine: FakeSpeech(), language: "en") { SpeechSettings(voice: "", speed: 1) }
        await aloud.start(chapter: 1, offset: 0)
        #expect(aloud.state == .stopped)
        #expect(aloud.notice == "Not connected")
    }

    @Test func theSpeedMapsAroundTheVoicesNormalRate() {
        let rate = { SpeechRate.rate(speed: $0, minimum: 0, normal: 0.5, maximum: 1) }
        #expect(rate(1) == 0.5)
        #expect(rate(0.5) == 0.25)
        #expect(rate(3) == 1)
        #expect(rate(2) == 0.75)
        #expect(rate(9) == 1)
        #expect(rate(0.1) == 0.25)
    }
}
