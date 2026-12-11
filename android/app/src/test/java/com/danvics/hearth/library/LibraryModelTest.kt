package com.danvics.hearth.library

import com.danvics.hearth.MainRule
import com.danvics.hearth.StandIn
import com.danvics.hearth.core.BookKind
import com.danvics.hearth.core.BookPlace
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.LibraryBook
import com.danvics.hearth.core.LibraryShelf
import com.danvics.hearth.reader.BookPlaces
import com.danvics.hearth.testCore
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** The Library's shelf over the core, against the stand-in's Library
 *  (Harbour Lights half read on the shelf "Stories", Field Guide.pdf). */
class LibraryModelTest {
    @get:Rule val main = MainRule()
    @get:Rule val tmp = TemporaryFolder()

    private suspend fun until(ok: suspend () -> Boolean) = withTimeout(15_000) {
        while (!ok()) delay(50)
    }

    private suspend fun <T> onMain(block: () -> T): T = withContext(Dispatchers.Main) { block() }

    /** An EPUB opens in the app's reader, a PDF on the PDF screen, and an
     *  audiobook (a kind with no reader here) in Hearth's web reader: it
     *  opened on the PDF screen. */
    @Test
    fun eachKindOpensWhereItCanBeRead() {
        assertEquals(BookOpening.Reader, BookOpening.of(book("Harbour Lights", id = 60)))
        assertEquals(BookOpening.Pdf, BookOpening.of(book("Field Guide", kind = BookKind.PDF, id = 61)))
        assertEquals(BookOpening.Web("/reader/63"), BookOpening.of(book("Tale", kind = BookKind.OTHER, id = 63)))
    }

    @Test
    fun shelfContinueShelvesAndActions() = runBlocking {
        StandIn().use { s ->
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            val m = onMain { LibraryModel(core) }
            // Never read here: not listed until Hearth's answer arrives.
            until { onMain { m.listed } && onMain { m.items }.size == 2 }
            val items = onMain { m.items }
            val book = items.first { it.kind == BookKind.EPUB }
            assertEquals("Harbour Lights", book.title)
            assertEquals("M. Ellery", book.author)
            assertTrue(book.percent > 0)
            // Continue reading: the book read on last, not the PDF never read.
            assertEquals(listOf("Harbour Lights"), onMain { m.continuing }.map { it.title })
            assertEquals(listOf("Stories"), onMain { m.shelves }.map { it.name })

            // The kinds, a shelf, the search (title, author, a shelf's name).
            onMain { m.show(KindFilter.Pdfs) }
            assertEquals(listOf("Field Guide"), onMain { m.shown }.map { it.title })
            onMain { m.show(KindFilter.All); m.pickShelf(1) }
            assertEquals(listOf("Harbour Lights"), onMain { m.shown }.map { it.title })
            onMain { m.pickShelf(1) }
            onMain { m.search("ellery") }
            assertEquals(listOf("Harbour Lights"), onMain { m.shown }.map { it.title })
            onMain { m.search("stories") }
            assertEquals(listOf("Harbour Lights"), onMain { m.shown }.map { it.title })
            onMain { m.search("") }

            // A shelf made, the PDF put on it; renamed; removed.
            onMain { m.addShelf("Guides") }
            until { onMain { m.shelves }.any { it.name == "Guides" } }
            val guides = onMain { m.shelves }.first { it.name == "Guides" }
            val pdf = onMain { m.items }.first { it.kind == BookKind.PDF }
            onMain { m.shelve(pdf, guides.id, true) }
            until { core.readerItems().first { it.fileId == pdf.fileId }.shelves.contains(guides.id) }
            onMain { m.renameShelf(guides, "Field guides") }
            until { onMain { m.shelves }.any { it.name == "Field guides" } }
            val renamed = onMain { m.shelves }.first { it.name == "Field guides" }
            onMain { m.deleteShelf(renamed) }
            until { onMain { m.shelves }.none { it.name == "Field guides" } && core.readerItems().first { it.fileId == pdf.fileId }.shelves.isEmpty() }

            // Kept offline: marked on the row.
            onMain { m.keepOffline(book, true) }
            until { core.readerKeptOffline(book.fileId) }
            onMain { m.reload() }
            assertTrue(onMain { m.kept }.contains(book.fileId))

            // Out of the Library: gone from the shelf at once and on Hearth.
            onMain { m.forget(pdf) }
            assertTrue(onMain { m.items }.none { it.fileId == pdf.fileId })
            until { core.readerItems().none { it.fileId == pdf.fileId } }
        }
    }

    /** A change on its way is not undone by another change landing first:
     *  a file taken out of the Library stays off the shelf while Hearth is
     *  still taking it out, though a later change (kept offline) lands
     *  and the device's copy, read then, still lists the file. Before the
     *  fix the landed change read the device and the file came back (seen
     *  on a slow CI machine as shelfContinueShelvesAndActions failing). */
    @Test
    fun aFileTakenOutStaysOutWhileAnotherChangeLands() = runBlocking {
        StandIn().use { s ->
            val real = testCore(s.origin, tmp.root)
            real.signIn("demo", "demo")
            real.readerRefresh()
            // Taking a file out waits here until the test lets it go on.
            val letGo = CompletableDeferred<Unit>()
            val core = object : HearthInterface by real {
                override suspend fun readerForget(fileId: Long) {
                    letGo.await()
                    real.readerForget(fileId)
                }
            }
            val m = onMain { LibraryModel(core) }
            until { onMain { m.listed && !m.refreshing } && onMain { m.items }.size == 2 }
            val pdf = onMain { m.items }.first { it.kind == BookKind.PDF }
            val book = onMain { m.items }.first { it.kind == BookKind.EPUB }

            onMain { m.forget(pdf) }
            onMain { m.keepOffline(book, true) }
            until { real.readerKeptOffline(book.fileId) }
            // The kept-offline change lands on the main thread within a few
            // ms; for a second after it, the file stays off the shelf.
            repeat(20) {
                assertTrue(onMain { m.items }.none { it.fileId == pdf.fileId })
                delay(50)
            }

            letGo.complete(Unit)
            until { real.readerItems().none { it.fileId == pdf.fileId } }
            until { onMain { m.kept }.contains(book.fileId) }
            assertTrue(onMain { m.items }.none { it.fileId == pdf.fileId })
        }
    }

    @Test
    fun theShelfFromTheDeviceOffline() = runBlocking {
        StandIn().use { s ->
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            core.readerRefresh()
            s.network(false)
            val m = onMain { LibraryModel(core) }
            // The first read is the device's: the whole shelf at once.
            assertEquals(2, onMain { m.items }.size)
            until { onMain { m.offline } }
            assertEquals(2, onMain { m.items }.size)
        }
    }

    @Test
    fun theLineUnderATitle() {
        val w = object : LibraryText.Words {
            override fun book() = "Book"
            override fun pdf() = "PDF"
            override fun percent(p: Int) = "$p%"
            override fun highlights(n: Int) = if (n == 1) "1 highlight" else "$n highlights"
            override fun ago(ms: Long) = "2 days ago"
        }
        val b = book(percent = 40.6, readAt = 1, marks = 3)
        assertEquals("Book · 40% · 2 days ago · 3 highlights", LibraryText.line(b, w))
        assertEquals("PDF", LibraryText.line(book(kind = BookKind.PDF), w))
        assertEquals("Book · 1 highlight", LibraryText.line(book(marks = 1), w))
    }

    @Test
    fun searchFoldsCaseAndAccents() {
        val shelves = listOf(LibraryShelf(1, "Román", 1))
        val items = listOf(book(title = "Les Misérables", shelves = listOf(1)), book(title = "Other", id = 2))
        assertEquals(1, LibraryText.shown(items, shelves, "MISER", KindFilter.All, null).size)
        assertEquals(1, LibraryText.shown(items, shelves, "roman les", KindFilter.All, null).size)
        assertEquals(0, LibraryText.shown(items, shelves, "les other", KindFilter.All, null).size)
        assertEquals(2, LibraryText.shown(items, shelves, "  ", KindFilter.Books, null).size)
        assertEquals(1, LibraryText.shown(items, shelves, "", KindFilter.All, 1).size)
    }

    @Test
    fun placesBetweenHearthAndReadium() = runBlocking {
        StandIn().use { s ->
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            core.readerRefresh()
            val id = core.readerItems().first { it.kind == BookKind.EPUB }.fileId
            val b = core.readerOpen(id)
            // Hearth's chapters: the title page, One, a note outside the
            // reading order, Two; Readium's pages: title, One, Two.
            assertEquals(4, b.chapters.size)
            assertEquals(1L, BookPlaces.chapterAt(b, 1))
            assertEquals(3L, BookPlaces.chapterAt(b, 2))
            assertNull(BookPlaces.pageOf(b, 2))
            assertEquals(3L, BookPlaces.nextChapter(b, 1))
            assertNull(BookPlaces.nextChapter(b, 3))
            // Opens where it was left: chapter One, at "She stood...".
            val o = BookPlaces.opening(b, b.place)
            assertEquals(1, o.page)
            assertEquals(1L, o.chapter)
            val q = core.readerPlaceQuote(id, 1, o.offset!!)
            assertTrue(q.highlight, q.highlight.startsWith("She stood"))
            assertFalse(b.place is BookPlace.Start)
        }
    }

    private fun book(
        title: String = "A",
        kind: BookKind = BookKind.EPUB,
        percent: Double = 0.0,
        readAt: Long = 0,
        marks: Long = 0,
        shelves: List<Long> = emptyList(),
        id: Long = 1,
    ) = LibraryBook(id, "/$title.epub", "$title.epub", kind, title, "", percent, readAt, 0, marks, shelves)
}
