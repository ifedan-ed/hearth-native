package com.danvics.hearth.reader

import android.app.Application
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.danvics.hearth.app.Timings
import com.danvics.hearth.core.BookMark
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.ReaderBook
import com.danvics.hearth.core.TextQuote
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import com.danvics.hearth.library.LibraryModel
import org.readium.r2.shared.publication.Locator
import org.readium.r2.shared.publication.Publication
import org.readium.r2.shared.util.asset.AssetRetriever
import org.readium.r2.shared.util.getOrElse
import org.readium.r2.shared.util.http.DefaultHttpClient
import org.readium.r2.shared.util.mediatype.MediaType
import org.readium.r2.streamer.PublicationOpener
import org.readium.r2.streamer.parser.DefaultPublicationParser
import java.io.File

/**
 * A book open in the reader: Hearth's reader state for it (the chapters,
 * the contents, the place, the highlights) and its EPUB opened by Readium
 * from the device's copy, at the place Hearth keeps (the web's and the
 * other apps' too). As the person reads, the place is saved on the device
 * and sent to Hearth (waiting while offline); the chapter shown and the
 * next are read onto the device for places and read aloud.
 *
 * Drawn from the device first: a book opened here before opens from its
 * kept state and copy without waiting for Hearth, whose answer follows.
 */
class ReaderModel(app: Application, val core: HearthInterface, val fileId: Long) : AndroidViewModel(app) {
    /** Hearth's state of the book (null until read). */
    var book by mutableStateOf<ReaderBook?>(null)
        private set

    /** The EPUB opened (null until it is), and where it opens. */
    var publication: Publication? = null
        private set
    var initial: Locator? = null
        private set

    /** The navigator's factory, made once for the book: the fragment
     *  manager remakes the navigator with it when the screen turns. */
    var factory: androidx.fragment.app.FragmentFactory? = null

    /** The publication is ready to show. */
    var ready by mutableStateOf(false)
        private set

    /** It could not be opened (offline and never fetched, not an EPUB). */
    var failed by mutableStateOf(false)
        private set

    /** The chapter shown (Hearth's count), and how far through the book. */
    var chapter by mutableStateOf<Long?>(null)
        private set
    var percent by mutableDoubleStateOf(0.0)
        private set

    private val jumps = MutableSharedFlow<Locator>(extraBufferCapacity = 1)

    /** How many times Hearth's answer moved the page after it was first
     *  drawn (the flows check that a reopen opens at the place this
     *  device sent, with no second move; read from the test's thread). */
    @Volatile var movesToHearth = 0
        private set

    /** Hearth's answer to the open was taken (or there was none). */
    @Volatile var answered = false
        private set

    /** A place to go to that came after the book was shown (Hearth's
     *  answer had a later place, read elsewhere, and nothing was turned
     *  here yet). */
    val jump: SharedFlow<Locator> = jumps.asSharedFlow()

    private val marksReady = MutableSharedFlow<Unit>(extraBufferCapacity = 1)

    /** More highlights can be drawn (a chapter's text reached the device). */
    val marksChanged: SharedFlow<Unit> = marksReady.asSharedFlow()

    /** The person has turned a page since the book opened. */
    private var moved = false
    private var saving: Job? = null
    /** The place to save: Readium's locator, its chapter, the first words. */
    private var pending: Triple<Locator, Long, suspend () -> String?>? = null
    private val readied = HashSet<Long>()

    init {
        load()
    }

    private fun load() = viewModelScope.launch {
        val kept = withContext(Dispatchers.IO) {
            try {
                core.readerBookKept(fileId)
            } catch (e: CoreException) {
                null
            }
        }
        // Hearth's answer, asked at once: it also puts the file on the
        // shelf and brings the highlights made elsewhere.
        val fresh = async(Dispatchers.IO) {
            try {
                core.readerOpen(fileId)
            } catch (e: CoreException) {
                null
            }
        }
        step("kept")
        val b = kept ?: fresh.await() ?: run {
            failed = true
            return@launch
        }
        book = b
        val pub = try {
            val local = withContext(Dispatchers.IO) { core.openFile(b.path).local }
            step("file-local")
            open(File(local)).also { step("readium-opened") }
        } catch (e: CoreException) {
            null
        }
        if (pub == null) {
            failed = true
            return@launch
        }
        initial = locatorOf(pub, b)
        step("place-found")
        publication = pub
        percent = b.percent
        ready = true
        // Hearth's answer when the book opened from the device: its
        // highlights, and its place when read on further elsewhere.
        val f = if (kept != null) fresh.await() else null
        if (kept != null && f != null) {
            book = f
            marksReady.tryEmit(Unit)
            if (!moved && f.place != kept.place) {
                locatorOf(pub, f)?.let {
                    movesToHearth++
                    jumps.tryEmit(it)
                }
            }
        }
        answered = true
    }

    /** The open taken apart in the timings log. */
    private fun step(label: String) = Timings.step(LibraryModel.OPEN_SPAN, label)

    /** The EPUB at [file] opened by Readium (null: it is not one). */
    private suspend fun open(file: File): Publication? = withContext(Dispatchers.IO) {
        val app = getApplication<Application>()
        val http = DefaultHttpClient()
        val assets = AssetRetriever(app.contentResolver, http)
        val opener = PublicationOpener(DefaultPublicationParser(app, http, assets, pdfFactory = null))
        val asset = assets.retrieve(file, MediaType.EPUB).getOrElse { return@withContext null }
        opener.open(asset, allowUserInteraction = false).getOrElse {
            asset.close()
            null
        }
    }

    /** Where [b]'s place is in [pub]: the page, how far into it, and the
     *  words there when the core knows them (so the drawn page finds the
     *  very paragraph, whatever the text size). */
    private suspend fun locatorOf(pub: Publication, b: ReaderBook): Locator? {
        val o = BookPlaces.opening(b, b.place)
        val link = pub.readingOrder.getOrNull(o.page) ?: return null
        val at = pub.locatorFromLink(link) ?: return null
        val quote = if (o.chapter != null && o.offset != null) {
            withTimeoutOrNull(QUOTE_WAIT_MS) {
                try {
                    withContext(Dispatchers.IO) { core.readerPlaceQuote(fileId, o.chapter, o.offset) }
                } catch (e: CoreException) {
                    null
                }
            }
        } else {
            null
        }
        return at.copy(
            locations = at.locations.copy(progression = o.at),
            text = quote?.let { Locator.Text(before = it.before, highlight = it.highlight, after = it.after) } ?: Locator.Text(),
        )
    }

    /** The reading order's page of [loc] in the publication shown. */
    fun pageOf(loc: Locator): Int? {
        // Without the fragment, and as Readium compares (a locator's href
        // may be written differently from its link's).
        val href = loc.href.removeFragment()
        return publication?.readingOrder?.indexOfFirst { it.url().removeFragment().isEquivalent(href) }?.takeIf { it >= 0 }
    }

    /** [chapter]'s page as a locator (Contents). */
    fun locatorOfChapter(chapter: Long, fragment: String): Locator? {
        val b = book ?: return null
        val pub = publication ?: return null
        val link = pub.readingOrder.getOrNull(BookPlaces.pageOf(b, chapter) ?: return null) ?: return null
        val at = pub.locatorFromLink(link) ?: return null
        return if (fragment.isEmpty()) at else at.copy(locations = at.locations.copy(fragments = listOf(fragment)))
    }

    /**
     * The page shown moved to [loc] ([firstWords]: the first words on
     * screen, read when saved): the chapter's text readied, the place
     * saved 800 ms after the turning stops.
     */
    fun located(loc: Locator, initial: Boolean, firstWords: suspend () -> String?) {
        if (!initial) moved = true
        val b = book ?: return
        val page = pageOf(loc)
        val ch = page?.let { BookPlaces.chapterAt(b, it) }
        if (ch == null) {
            Log.w(TAG, "place without a chapter: ${loc.href} (page $page)")
            return
        }
        show(b, ch)
        if (initial) return
        save(loc, ch, firstWords)
    }

    /**
     * [chapter] chosen in Contents and gone to at [loc]: shown and saved
     * at once, whatever Readium tells later (it tells the same chapter).
     */
    fun chose(chapter: Long, loc: Locator) {
        val b = book ?: return
        moved = true
        show(b, chapter)
        save(loc, chapter) { null }
    }

    private fun show(b: ReaderBook, ch: Long) {
        if (ch == chapter) return
        Log.i(TAG, "chapter $ch")
        chapter = ch
        ready(ch)
        BookPlaces.nextChapter(b, ch)?.let(::ready)
    }

    private fun save(loc: Locator, ch: Long, firstWords: suspend () -> String?) {
        pending = Triple(loc, ch, firstWords)
        saving?.cancel()
        saving = viewModelScope.launch {
            delay(SAVE_AFTER_MS)
            saveNow()
        }
    }

    /** Saves the place now (the reader leaving the screen). */
    fun flush() {
        if (pending == null) return
        saving?.cancel()
        viewModelScope.launch { saveNow() }
    }

    private suspend fun saveNow() {
        val (loc, ch, words) = pending ?: return
        pending = null
        val first = try {
            words()?.trim()?.takeIf { it.isNotEmpty() }
        } catch (e: Exception) {
            null
        }
        val p = withContext(Dispatchers.IO) {
            try {
                core.readerSaveEpubPlace(fileId, ch, loc.locations.progression ?: 0.0, first).also {
                    // Offline: the place waits on the device for the next send.
                    runCatching { core.readerSendPlaces() }
                }
            } catch (e: CoreException) {
                null
            }
        }
        if (p != null) percent = p
    }

    /** Reads [ch]'s text onto the device (once per opening). */
    private fun ready(ch: Long) {
        if (!readied.add(ch)) return
        viewModelScope.launch(Dispatchers.IO) {
            try {
                core.readerChapterReady(fileId, ch)
                marksReady.tryEmit(Unit)
            } catch (e: CoreException) {
                readied.remove(ch)
            }
        }
    }

    /** Waits for [ch]'s text on the device (read aloud's start). */
    suspend fun chapterText(ch: Long) = withContext(Dispatchers.IO) {
        try {
            core.readerChapterReady(fileId, ch)
            true
        } catch (e: CoreException) {
            false
        }
    }

    /** The highlights whose chapter text is on the device, with their
     *  words and surroundings (for Readium's decorations). */
    fun marks(): List<Pair<BookMark, TextQuote>> {
        val b = book ?: return emptyList()
        return b.marks.mapNotNull { m ->
            val q = try {
                core.readerQuote(fileId, m.chapter, m.start, m.end)
            } catch (e: CoreException) {
                null
            }
            q?.let { m to it }
        }
    }

    override fun onCleared() {
        publication?.close()
    }

    companion object {
        private const val TAG = "hearth.reader"

        /** The turning stopped this long: the place is saved. */
        const val SAVE_AFTER_MS = 800L

        /** How long opening waits for the place's words before going by
         *  how far into the chapter alone. */
        const val QUOTE_WAIT_MS = 1500L
    }
}
