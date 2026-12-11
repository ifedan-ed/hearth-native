package com.danvics.hearth.library

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.danvics.hearth.app.words
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.BookKind
import com.danvics.hearth.core.LibraryBook
import com.danvics.hearth.core.LibraryShelf
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * The Library's shelf (the web's /files/library): its files from the
 * device at once (the core's store, synchronous: the first frame has
 * them), Hearth's answer behind them; Continue reading; the shelves; the
 * search, the kind and the shelf chosen; and what the person does to a
 * file (shelve it, keep it offline, take it out of the Library) or to a
 * shelf (make, rename, remove).
 */
class LibraryModel(val core: HearthInterface) : ViewModel() {
    /** Every file of the Library, latest opened first. */
    var items by mutableStateOf<List<LibraryBook>>(emptyList())
        private set

    /** Continue reading: read on last and not finished (at most four). */
    var continuing by mutableStateOf<List<LibraryBook>>(emptyList())
        private set

    /** The shelves. */
    var shelves by mutableStateOf<List<LibraryShelf>>(emptyList())
        private set

    /** The files kept offline, by id. */
    var kept by mutableStateOf<Set<Long>>(emptySet())
        private set

    /** Hearth's Library was read on this device at least once: an empty
     *  shelf is then empty, not still loading. */
    var listed by mutableStateOf(false)
        private set

    /** A refresh is on its way (pull to refresh's spinner). */
    var refreshing by mutableStateOf(false)
        private set

    /** Hearth could not be reached at the last refresh. */
    var offline by mutableStateOf(false)
        private set

    /** The words searched for (empty: no search). */
    var query by mutableStateOf("")
        private set

    /** All, Books or PDFs. */
    var kind by mutableStateOf(KindFilter.All)
        private set

    /** The shelf chosen (null: every file). */
    var shelf by mutableStateOf<Long?>(null)
        private set

    /** The person's changes still on their way to the core. Until they
     *  land, the device's copy lags the screen, so reading it back would
     *  undo what the screen already shows (a file just taken out of the
     *  Library returns to the shelf when another change's read lands
     *  first). Reads are held while any is pending; the last change to
     *  land reads the device once for all of them. Main thread only. */
    private var pending = 0

    private val problems = MutableSharedFlow<String>(extraBufferCapacity = 4)

    /** Refusals and failures, for the snackbar. */
    val problem: SharedFlow<String> = problems.asSharedFlow()

    init {
        reload()
        refresh()
    }

    /** The files the search, the kind and the shelf leave. */
    val shown: List<LibraryBook>
        get() = LibraryText.shown(items, shelves, query, kind, shelf)

    /** Reads the shelf, Continue reading and the shelves from the device. */
    fun reload() {
        items = ended(emptyList()) { core.readerItems() }
        continuing = ended(emptyList()) { core.readerContinue() }
        shelves = ended(emptyList()) { core.readerShelves() }
        kept = items.filter { ended(false) { core.readerKeptOffline(it.fileId) } }.map { it.fileId }.toSet()
        listed = ended(false) { core.readerListed() }
        // A shelf removed elsewhere is no longer a choice.
        if (shelf != null && shelves.none { it.id == shelf }) shelf = null
    }

    /** Hearth's Library brought to the device (places read offline go
     *  first), then read again. */
    fun refresh() {
        if (refreshing) return
        refreshing = true
        viewModelScope.launch {
            try {
                withContext(Dispatchers.IO) { core.readerRefresh() }
                offline = false
            } catch (e: CoreException.Offline) {
                offline = true
            } catch (e: CoreException) {
                say(e)
            }
            refreshing = false
            reloadIfSettled()
        }
    }

    fun search(q: String) {
        query = q
    }

    fun show(k: KindFilter) {
        kind = k
    }

    /** Shows [id]'s files (null, or the shelf already chosen: every file). */
    fun pickShelf(id: Long?) {
        shelf = if (id == shelf) null else id
    }

    // --- A file -------------------------------------------------------

    /** Puts [b] on [shelf] or takes it off. */
    fun shelve(b: LibraryBook, shelf: Long, on: Boolean) {
        // The row shows it at once; the core's answer redraws it after.
        items = items.map { if (it.fileId == b.fileId) it.copy(shelves = if (on) it.shelves + shelf else it.shelves - shelf) else it }
        act { core.readerShelve(shelf, b.fileId, on) }
    }

    /** Keeps [b] offline (its bytes, and an EPUB's chapters' text for read
     *  aloud) or lets it go. */
    fun keepOffline(b: LibraryBook, on: Boolean) {
        kept = if (on) kept + b.fileId else kept - b.fileId
        act { core.readerKeepOffline(b.fileId, on) }
    }

    /** Takes [b] out of the Library (the file stays in Files). */
    fun forget(b: LibraryBook) {
        items = items.filter { it.fileId != b.fileId }
        continuing = continuing.filter { it.fileId != b.fileId }
        act { core.readerForget(b.fileId) }
    }

    /** A file was opened in the reader: it is on the shelf now. */
    fun opened() {
        reloadIfSettled()
        refresh()
    }

    // --- Shelves ------------------------------------------------------

    fun addShelf(name: String, then: (LibraryShelf) -> Unit = {}) {
        pending++
        viewModelScope.launch {
            try {
                then(withContext(Dispatchers.IO) { core.readerShelfAdd(name) })
            } catch (e: CoreException) {
                say(e)
            }
            landed()
        }
    }

    fun renameShelf(s: LibraryShelf, name: String) = act { core.readerShelfRename(s.id, name) }

    fun deleteShelf(s: LibraryShelf) {
        if (shelf == s.id) shelf = null
        shelves = shelves.filter { it.id != s.id }
        act { core.readerShelfDelete(s.id) }
    }

    /** Runs [block] (one change) on the core's side; counted in [pending]
     *  from the call, so a read landing meanwhile cannot undo it. */
    private fun act(block: suspend () -> Unit) {
        pending++
        viewModelScope.launch {
            try {
                withContext(Dispatchers.IO) { block() }
            } catch (e: CoreException.Offline) {
                offline = true
                problems.tryEmit(OFFLINE)
            } catch (e: CoreException) {
                say(e)
            }
            landed()
        }
    }

    /** One change has landed; the last one reads the device. */
    private fun landed() {
        pending--
        reloadIfSettled()
    }

    /** Reads the device unless a change is still on its way ([pending]). */
    private fun reloadIfSettled() {
        if (pending == 0) reload()
    }

    private fun say(e: CoreException) {
        val w = e.words()
        if (w.isNotEmpty()) problems.tryEmit(w)
    }

    /** [read], or [empty] once the session has ended under it. */
    private inline fun <T> ended(empty: T, read: () -> T): T = try {
        read()
    } catch (e: CoreException) {
        empty
    }

    companion object {
        /** [problem]'s word for a change that needs Hearth while offline
         *  (the screen shows its own sentence for it). */
        const val OFFLINE = "offline"

        /** The tab's tap to the shelf's first rows drawn (the screen
         *  starts and ends it: the model has no Android clock). */
        const val SHELF_SPAN = "library-shelf-first-rows"

        /** A book's tap to its first text drawn. */
        const val OPEN_SPAN = "library-book-open"

        /** A chapter chosen in Contents to its text drawn. */
        const val JUMP_SPAN = "library-chapter-jump"

        /** A book's tap to Readium telling its first place (the open plus
         *  Readium's 100 ms debounce of places): measured, not budgeted. */
        const val PLACED_SPAN = "library-book-placed"
    }
}

/** Where a Library file opens, decided in one place: an EPUB in the app's
 *  own reader, a PDF on the PDF screen, and a kind this build has no
 *  reader of its own for (an audiobook, since Hearth's Library plays them)
 *  in Hearth's web reader, which opens every kind the Library holds. */
sealed interface BookOpening {
    data object Reader : BookOpening
    data object Pdf : BookOpening
    data class Web(val path: String) : BookOpening

    companion object {
        fun of(b: LibraryBook): BookOpening = of(b.kind, b.fileId)

        fun of(kind: BookKind, fileId: Long): BookOpening = when (kind) {
            BookKind.EPUB -> Reader
            BookKind.PDF -> Pdf
            BookKind.OTHER -> Web("/reader/$fileId")
        }
    }
}
