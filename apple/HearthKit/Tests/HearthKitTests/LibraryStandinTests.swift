// The Library's models over the real core, against the stand-in Hearth:
// the shelf from Hearth with Continue reading, the book opened at its
// kept words ("She stood and watched it", where the stand-in leaves it),
// read aloud starting with that sentence and moving on when the voice
// ends it, and the place saved and sent.

import Foundation
import HearthCore
import Testing
@testable import HearthKit

@MainActor
@Suite(.enabled(if: standin != nil, "HN_STANDIN_ORIGIN names the stand-in Hearth"))
struct LibraryStandinTests {
    @Test func theShelfABookAtItsPlaceAndReadAloud() async throws {
        let events = CoreEvents()
        let (core, _) = try makeCore(MemorySecrets(), events: events)
        let app = AppModel(core: core, events: events.stream, budgets: budgets(), links: links, store: MemoryStore())
        let run = Task { await app.run() }
        defer { run.cancel() }
        step("signing in")
        app.signIn.login = "demo"
        app.signIn.password = "demo"
        await app.signIn.submitCredentials()
        step("shelf")
        let library = try #require(app.library)
        await library.appeared()
        let book = try #require(library.books.first { $0.title == "Harbour Lights" })
        #expect(book.kind == .epub)
        #expect(library.books.contains { $0.kind == .pdf })
        #expect(library.continueReading.map(\.fileId) == [book.fileId])
        #expect(library.shelfNames(of: book) == ["Stories"])

        // Opened at the kept place: the page finds it by its words.
        step("open")
        let reader = ReaderModel(core: core, fileId: book.fileId, budgets: budgets(), saveDelay: .zero)
        await reader.open()
        let opening = try #require(reader.opening)
        #expect(opening.readingIndex == 1)
        #expect(opening.quote?.highlight.hasPrefix("She stood and watched it") == true)

        // The page drawn there, then read aloud from its first words.
        reader.moved(readingIndex: opening.readingIndex, progression: opening.progression,
                     words: opening.quote?.highlight, before: opening.quote?.before)
        // Awaited outside #require (see LibraryTests: no await inside a
        // swift-testing macro here).
        step("aloud start")
        let found = await reader.aloudStart()
        let start = try #require(found)
        step("core read aloud")
        let speech = FakeSpeech()
        let aloud = AloudController(run: try core.readerAloud(fileId: book.fileId), engine: speech,
                                    language: reader.book?.language ?? "") { SpeechSettings(voice: "", speed: 1) }
        await aloud.start(chapter: start.chapter, offset: start.offset)
        #expect(aloud.piece?.text.hasPrefix("She stood and watched it") == true)
        let first = aloud.piece
        step("next piece")
        speech.end()
        for _ in 0..<200 where speech.said.count < 2 { try await Task.sleep(for: .milliseconds(10)) }
        #expect(speech.said.count == 2)
        #expect(aloud.piece != first)
        #expect((aloud.piece?.start ?? 0) >= (first?.end ?? 0))
        step("save")
        aloud.stop()

        // A move saved and sent; the shelf shows the new percent.
        reader.moved(readingIndex: 2, progression: 0.5, words: nil, before: nil)
        await reader.saving?.value
        #expect(reader.percent > book.percent)
        library.reload()
        #expect(library.books.first { $0.fileId == book.fileId }?.percent == reader.percent)
    }

    /// Where the walk through the real core is, printed: the quick lane on
    /// macOS aborted inside this test ("freed pointer was not the last
    /// allocation"); the last step printed names the call. Diagnosis only,
    /// removed with the fix.
    private func step(_ name: String) {
        print("library-standin step: \(name)")
    }

    @Test func piecesAreCutAsTheWebCutsThem() {
        let pieces = speechPieces(text: "Hi. She stood and watched it for a long time. The end came.")
        // "Hi." is short: joined to the next sentence.
        #expect(pieces.first?.text.hasPrefix("Hi. She stood") == true)
        #expect(pieces.count == 2)
    }
}
