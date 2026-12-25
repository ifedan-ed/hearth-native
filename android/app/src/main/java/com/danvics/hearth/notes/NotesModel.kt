package com.danvics.hearth.notes

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.danvics.hearth.app.words
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.NoteBookInfo
import com.danvics.hearth.core.NoteRow
import com.danvics.hearth.core.NoteScopeArg
import com.danvics.hearth.core.NoteTagInfo
import com.danvics.hearth.core.NoteTagRenamed
import com.danvics.hearth.platform.NotesEvents
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * Notes' lists: the folder shown (every note, a notebook, a section or a
 * tag's pages),
 * its rows from the device at once (the core's store, synchronous: the
 * first frame has them) and Hearth's answer behind them, the notebooks
 * for the folders screen and the move sheet, a search, and what the
 * person does to notes (new, pin, move, delete) and to notebooks and
 * sections (made, renamed, moved, deleted: [editing] is the question
 * being asked, NotesFolders.kt the rules). The open note is [open]; the
 * editor's own state is [PageModel]'s.
 *
 * [clock] gives now and the time zone's offset, so the groups and times
 * are what the person's clock says (and a test's fixed one).
 */
class NotesModel(
    val core: HearthInterface,
    private val events: NotesEvents,
    private val clock: Clock = Clock.System,
) : ViewModel() {
    /** The folder shown. */
    var scope by mutableStateOf<NoteScopeArg>(NoteScopeArg.All)
        private set

    /** The rows read so far (pages of [PAGE], more as the list nears its end). */
    var rows by mutableStateOf<List<NoteRow>>(emptyList())
        private set

    /** How many notes the folder holds. */
    var count by mutableIntStateOf(0)
        private set

    /** How many notes there are in all (the folders screen's first row). */
    var allCount by mutableIntStateOf(0)
        private set

    /** The notebooks and their sections, from the device. */
    var books by mutableStateOf<List<NoteBookInfo>>(emptyList())
        private set

    /** The inbox's section (Quick Notes; 0 until Hearth has made it). */
    var inbox by mutableLongStateOf(0L)
        private set

    /** Each section's note count, by its id. */
    var sectionCounts by mutableStateOf<Map<Long, Int>>(emptyMap())
        private set

    /** Every tag with its number of pages, by name, from the device. */
    var tags by mutableStateOf<List<NoteTagInfo>>(emptyList())
        private set

    /** The folders' place shows the tags. */
    var atTags by mutableStateOf(false)

    /** The tag whose pages are being asked of Hearth, or null. */
    var loadingTag by mutableStateOf<String?>(null)
        private set

    /** The search typed (null: not searching). */
    var query by mutableStateOf<String?>(null)
        private set

    /** What the search found: the device's at each keystroke, then
     *  Hearth's (every word of every note) added behind. */
    var found by mutableStateOf<List<NoteRow>>(emptyList())
        private set

    /** The note open in the editor (its id), or null. */
    var open by mutableStateOf<String?>(null)
        private set

    /** Grows each time a note is opened: the editor's key (a note made
     *  here changes its id once while open, and must not open again). */
    var opened by mutableIntStateOf(0)
        private set

    /** The note just made (its editor starts with the caret in the title). */
    var fresh by mutableStateOf<String?>(null)
        private set

    /** The diary shown, while [showsDiary]. */
    val diary = DiaryModel(core, clock)

    /** The folder shown is a diary: its calendar and months take the
     *  list's place. */
    val showsDiary: Boolean get() = Folders.diaryOf(books, scope) != null

    /** A day's page is being asked for. */
    var openingDay by mutableStateOf(false)
        private set

    /** Grows with each [reload], for what reads the device by itself. */
    var revision by mutableIntStateOf(0)
        private set

    /** Hearth could not be reached at the last refresh. */
    var offline by mutableStateOf(false)
        private set

    /** The folder change being asked about (a name, a place, a
     *  confirmation), or null. */
    var editing by mutableStateOf<FolderEdit?>(null)

    /** Notebooks and sections made offline that Hearth has made since:
     *  placeholder to Hearth's id (a scope still on the placeholder
     *  follows it). */
    private val made = mutableMapOf<Long, Long>()

    /** Tags renamed here, by their old name in small letters: a list still
     *  on the old one follows it. */
    private val renamedTags = mutableMapOf<String, String>()

    /** A note left (on a phone) for a tag's pages: gone back to from them,
     *  over the list it was opened from ([listed]; else the folders). */
    private data class Left(val note: String, val scope: NoteScopeArg, val listed: Boolean)

    private val left = ArrayDeque<Left>()

    private val problems = MutableSharedFlow<String>(extraBufferCapacity = 4)

    /** Refusals and failures, for the snackbar. */
    val problem: SharedFlow<String> = problems.asSharedFlow()

    private val renames = MutableSharedFlow<Pair<String, NoteTagRenamed>>(extraBufferCapacity = 1)

    /** A tag (its old name) was renamed: how many pages changed, for the
     *  snackbar. */
    val tagRenamed: SharedFlow<Pair<String, NoteTagRenamed>> = renames.asSharedFlow()

    private val diaries = MutableSharedFlow<Unit>(extraBufferCapacity = 1)

    /** A diary was made and is shown: the screen goes to its list. */
    val diaryMade: SharedFlow<Unit> = diaries.asSharedFlow()

    private var searching: Job? = null

    /** Notes deleted here whose deletion the core has not finished: kept
     *  out of every read until it has, so a read already under way (a
     *  move's, the core's word for an earlier change) cannot bring one
     *  back. Main thread only. */
    private val deleting = mutableSetOf<String>()

    init {
        reload()
        refresh()
        viewModelScope.launch { events.listChanged.collect { reload() } }
        // A note made here got Hearth's id: the open one follows it.
        viewModelScope.launch {
            events.renamed.collect { (from, to) ->
                if (open == from) open = to
                if (fresh == from) fresh = to
                left.replaceAll { if (it.note == from) it.copy(note = to) else it }
                reload()
            }
        }
        viewModelScope.launch {
            events.folderMade.collect { (from, to) ->
                made[from] = to
                diary.follow(from, to)
                reload()
            }
        }
    }

    /** The folder's name for its large title: null for every note (the
     *  screen says "Notes"). */
    val scopeName: String?
        get() = when (val s = scope) {
            NoteScopeArg.All -> null
            is NoteScopeArg.Notebook -> books.firstOrNull { it.id == s.id }?.name
            // A diary goes by its own name: its one section is all of it.
            is NoteScopeArg.Section -> Folders.diaryOf(books, s)?.name ?: books.flatMap { it.sections }.firstOrNull { it.id == s.id }?.name
            is NoteScopeArg.Tag -> "#${s.tag}"
        }

    /** The phone shows its folders, no list (Notes' first screen): New
     *  goes into the core's default folder, not the last list's. Set by
     *  NotesPlace. */
    var atFolders = false

    /** The section new notes go into from this folder (null: the core's
     *  choice, the default folder Notes). */
    private val newInto: Long?
        get() = if (atFolders) null else when (val s = scope) {
            is NoteScopeArg.Section -> s.id
            // A notebook's notes: its first section.
            is NoteScopeArg.Notebook -> books.firstOrNull { it.id == s.id }?.sections?.firstOrNull()?.id
            else -> null
        }

    /** Shows [s]'s notes (a tag's are asked of Hearth behind them). */
    fun show(s: NoteScopeArg) {
        left.clear()
        list(s)
    }

    private fun list(s: NoteScopeArg) {
        scope = s
        reload()
        if (s is NoteScopeArg.Tag) loadTag(s.tag)
    }

    private fun readRows(limit: Int) {
        val nowMs = clock.now()
        val zone = clock.offsetMinutes(nowMs)
        val read = ended(emptyList()) { core.notesList(scope, limit.toUInt(), 0u, nowMs, zone) }
        rows = read.filter { it.id !in deleting }
        // A delete can still be waiting for the store or just for Hearth.
        val hidden = read.size - rows.size
        count = (ended(0) { core.notesCount(scope).toInt() } - hidden).coerceAtLeast(0)
    }

    /** Reads the folder, the notebooks and the counts from the device. */
    fun reload() {
        readRows(rows.size.coerceAtLeast(PAGE))
        allCount = if (scope == NoteScopeArg.All) count else ended(0) { core.notesCount(NoteScopeArg.All).toInt() }
        books = ended(emptyList()) { core.notesBooks() }
        inbox = ended(0L) { core.notesInbox() }
        tags = ended(emptyList()) { core.notesTags() }
        // The folder shown may have been made on Hearth or deleted.
        Folders.current(books, scope, made, renamedTags).takeIf { it != scope }?.let { now ->
            scope = now
            return reload()
        }
        sectionCounts = books.flatMap { it.sections }.associate { s -> s.id to ended(0) { core.notesCount(NoteScopeArg.Section(s.id)).toInt() } }
        Folders.diaryOf(books, scope)?.let { book ->
            val s = scope as NoteScopeArg.Section
            ended(Unit) { diary.read(s.id, book.canEdit) }
        }
        query?.let(::searchHere)
        revision++
    }

    /** [reload] on the main thread, from any thread (a page's run ended:
     *  its last save may have changed its row). */
    fun reloadSoon() {
        viewModelScope.launch { reload() }
    }

    /** More rows when the list nears its end. */
    fun more() {
        if (rows.size >= count) return
        // Include the last visible row. A swipe can shorten the list before
        // the store changes, and a store change can beat its list event.
        val last = rows.lastOrNull() ?: return readRows(PAGE + deleting.size)
        val nowMs = clock.now()
        val page = ended(emptyList()) {
            core.notesList(scope, (PAGE + 1).toUInt(), rows.lastIndex.toUInt(), nowMs, clock.offsetMinutes(nowMs))
        }
        val next = page.drop(1)
        val ids = next.mapTo(hashSetOf()) { it.id }
        if (page.firstOrNull()?.id != last.id || deleting.any { it in ids } || rows.any { it.id in ids }) {
            // Read one consistent prefix, including the requested page.
            readRows(rows.size + PAGE + deleting.size)
        } else if (next.isNotEmpty()) {
            rows = rows + next
        }
    }

    /** The lists are on screen or not: while they are and the app is in
     *  front, the core brings Notes up to date whenever Hearth says files
     *  changed (pages are files), and the lists redraw on its word. */
    fun watchLists(shown: Boolean) = core.notesWatch(shown)

    /** Hearth's notes brought to the device (the lists redraw on the
     *  core's word). */
    fun refresh() {
        viewModelScope.launch {
            try {
                withContext(Dispatchers.IO) { core.notesRefresh() }
                offline = false
            } catch (e: CoreException.Offline) {
                offline = true
            } catch (e: CoreException) {
                say(e)
            }
            reload()
        }
    }

    // --- Search -------------------------------------------------------

    /** Searches for [q] (null ends the search): the device's matches at
     *  once, Hearth's a moment after typing stops. */
    fun search(q: String?) {
        query = q
        searching?.cancel()
        if (q == null) {
            found = emptyList()
            return
        }
        searchHere(q)
        if (q.isBlank()) return
        searching = viewModelScope.launch {
            delay(SEARCH_AFTER_MS)
            val nowMs = clock.now()
            val there = try {
                withContext(Dispatchers.IO) { core.notesSearchHearth(q, nowMs, clock.offsetMinutes(nowMs)) }
            } catch (e: CoreException) {
                return@launch
            }
            val seen = found.map { it.id }.toHashSet()
            found = found + there.filter { it.id !in seen }
        }
    }

    private fun searchHere(q: String) {
        val nowMs = clock.now()
        found = if (q.isBlank()) {
            emptyList()
        } else {
            ended(emptyList()) { core.notesSearch(q, nowMs, clock.offsetMinutes(nowMs)) }.filter { it.id !in deleting }
        }
    }

    // --- Notes --------------------------------------------------------

    /** Opens the note [id] (null closes it). */
    fun openNote(id: String?) {
        if (id == null) fresh = null else opened++
        open = id
    }

    /** A new note (a Quick Note with [quick]) in this folder's section,
     *  opened at once. */
    fun newNote(quick: Boolean = false) {
        viewModelScope.launch {
            val id = try {
                withContext(Dispatchers.IO) { core.notesNew(if (quick) null else newInto, quick) }
            } catch (e: CoreException) {
                say(e)
                return@launch
            }
            fresh = id
            opened++
            open = id
        }
    }

    /** Opens [day]'s page of the diary shown, made when there is none
     *  (offline: on the device). */
    fun openDay(day: java.time.LocalDate) {
        if (openingDay) return
        openingDay = true
        val section = diary.section
        viewModelScope.launch {
            try {
                val id = withContext(Dispatchers.IO) { core.notesOpenDay(section, day.toString()) }
                reload()
                openNote(id)
            } catch (e: CoreException) {
                say(e)
            } finally {
                openingDay = false
            }
        }
    }

    /** Waits for the next day, then marks it in the diary shown. */
    suspend fun nextDay() {
        delay(ended(DAY_MS) { diary.msToTomorrow() })
        reload()
    }

    /** Opens today's page of the diary shown. */
    fun openToday() = openDay(ended(diary.today) { diary.todayNow() })

    /** The open note [id] was renamed as it is typed: its row shows the
     *  new title at once (the device's row follows at the page's save). */
    fun titled(id: String, title: String) {
        rows = rows.map { if (it.id == id) it.copy(title = title) else it }
        found = found.map { if (it.id == id) it.copy(title = title) else it }
    }

    /** Pins or unpins [row] on this device. */
    fun pin(row: NoteRow, on: Boolean) {
        ended(Unit) { core.notesPin(row.id, on) }
        reload()
    }

    /** Deletes [row] (to Hearth's trash; queued while offline). */
    fun delete(row: NoteRow) {
        if (open == row.id) open = null
        // Gone from the list at once, and from every read until the core
        // has deleted it; the core's word redraws the list after.
        if (!deleting.add(row.id)) return
        val before = rows.size
        rows = rows.filter { it.id != row.id }
        if (rows.size < before) count = (count - 1).coerceAtLeast(0)
        found = found.filter { it.id != row.id }
        act(done = { deleting -= row.id }) { core.notesDelete(row.id) }
    }

    /** Moves [row] into [section]. */
    fun move(row: NoteRow, section: Long) = act { core.notesMove(row.id, section) }

    /** Whether [row] is in the inbox (Quick Notes, or waiting for it),
     *  where a swipe files it into a notebook rather than pinning it. */
    fun inInbox(row: NoteRow): Boolean = row.sectionId == inbox || row.sectionId == 0L

    /** Quick capture: [draft] filed into the inbox at once (offline too),
     *  then sent; on the model's scope, so closing the sheet stops none of
     *  it. */
    fun capture(draft: CaptureDraft) {
        viewModelScope.launch {
            try {
                Captures.save(core, draft)
            } catch (e: CoreException) {
                say(e)
            }
            reload()
        }
    }

    // --- Tags ----------------------------------------------------------

    /** Brings [tag]'s pages from Hearth. Without it the pages last known
     *  stand; that some are missing is said. */
    private fun loadTag(tag: String) {
        loadingTag = tag
        viewModelScope.launch {
            try {
                withContext(Dispatchers.IO) { core.notesLoadTag(tag) }
            } catch (e: CoreException) {
                if (e !is CoreException.Offline || ended(0) { core.notesCount(NoteScopeArg.Tag(tag)).toInt() } < tagCount(tag)) say(e)
            }
            if (loadingTag == tag) loadingTag = null
            reload()
        }
    }

    /** On how many pages [tag] is. */
    fun tagCount(tag: String): Int = tags.firstOrNull { it.tag.equals(tag, ignoreCase = true) }?.count?.toInt() ?: 0

    /** The tag [tag] would become one with, renamed to [name]. */
    fun tagJoined(tag: String, name: String): NoteTagInfo? = ended(null) { core.notesTagJoined(tag, name) }

    /** Renames [tag], and those under it, on every page the person may
     *  change (needs Hearth); a list of it follows. */
    fun renameTag(tag: String, name: String) {
        viewModelScope.launch {
            try {
                val done = withContext(Dispatchers.IO) { core.notesRenameTag(tag, name) }
                renamedTags -= done.tag.lowercase()
                if (!done.tag.equals(tag, ignoreCase = true)) renamedTags[tag.lowercase()] = done.tag
                // Also when only its letters' case is new.
                (scope as? NoteScopeArg.Tag)?.let { if (it.tag.equals(tag, ignoreCase = true)) scope = NoteScopeArg.Tag(done.tag) }
                renames.tryEmit(tag to done)
            } catch (e: CoreException) {
                say(e)
            }
            reload()
        }
    }

    /** From the open note to [tag]'s pages in its place (a phone), which
     *  [backToNote] leaves again; [listed]: a list lay under the note. */
    fun leaveForTag(tag: String, listed: Boolean) {
        open?.let { left.addLast(Left(it, scope, listed)) }
        openNote(null)
        list(NoteScopeArg.Tag(tag))
    }

    /** Back from a tag's pages to the note they were opened from: whether
     *  a list lies under it, or null when there is none to go back to. */
    fun backToNote(): Boolean? {
        val was = left.removeLastOrNull() ?: return null
        list(Folders.current(books, was.scope, made, renamedTags))
        openNote(was.note)
        return was.listed
    }

    /** Puts a tag, as typed, on the open [page]. */
    fun addTag(page: PageModel, typed: String) = changeTags(page) { page.addTag(typed) }

    /** Takes [tag] off the open [page]. */
    fun removeTag(page: PageModel, tag: String) = changeTags(page) { page.removeTag(tag) }

    /** [change] on the device at once, then sent (it waits while Hearth is
     *  out of reach); one Hearth refuses is undone, and why is said. */
    private fun changeTags(page: PageModel, change: () -> Unit) {
        try {
            change()
        } catch (e: CoreException) {
            return say(e)
        }
        viewModelScope.launch {
            try {
                withContext(Dispatchers.IO) { page.sendTags() }
            } catch (e: CoreException) {
                say(e)
            }
            page.readTags()
        }
    }

    // --- Notebooks and sections ----------------------------------------

    /** What [folder] allows. */
    fun actions(folder: NoteFolder): FolderActions = Folders.actions(books, folder)

    /** Where [folder] can be moved to. */
    fun places(folder: NoteFolder): List<FolderPlace> = Folders.places(books, folder)

    /** The person has no diary of their own yet, so New notebook offers
     *  one. */
    val canMakeDiary: Boolean get() = books.none { it.diary && !it.shared }

    /** Makes a notebook (Hearth adds its first section), or a [diary],
     *  which is then shown. */
    fun createNotebook(name: String, diary: Boolean) {
        var id = 0L
        act(done = { if (diary && id != 0L) showDiary(id) }) { id = core.notesCreateNotebook(name, diary) }
    }

    private fun showDiary(id: Long) {
        books = ended(emptyList()) { core.notesBooks() }
        val section = books.firstOrNull { it.id == id }?.sections?.firstOrNull() ?: return
        show(NoteScopeArg.Section(section.id))
        diaries.tryEmit(Unit)
    }

    /** Makes a section at the end of notebook [book]. */
    fun createSection(book: Long, name: String) = act { core.notesCreateSection(book, name) }

    /** Renames [folder]. */
    fun rename(folder: NoteFolder, name: String) = act { core.notesRenameFolder(folder.kind, folder.id, name) }

    /** Moves [folder] just after [after] (0: first). */
    fun move(folder: NoteFolder, after: Long) = act { core.notesMoveFolder(folder.kind, folder.id, after) }

    /** Deletes [folder] with its notes (to Hearth's trash), or leaves a
     *  shared notebook. */
    fun delete(folder: NoteFolder) = act { core.notesDeleteFolder(folder.kind, folder.id) }

    /** [block] off the main thread, then [done] and a [reload] on it. */
    private fun act(done: () -> Unit = {}, block: suspend () -> Unit) {
        viewModelScope.launch {
            try {
                withContext(Dispatchers.IO) { block() }
            } catch (e: CoreException) {
                say(e)
            }
            done()
            reload()
        }
    }

    private fun say(e: CoreException) {
        val w = e.words()
        if (w.isNotEmpty()) problems.tryEmit(w)
    }

    /** [read], or [empty] once the session has ended under it (signed out,
     *  wiped: the shell is leaving for sign-in). */
    private inline fun <T> ended(empty: T, read: () -> T): T = try {
        read()
    } catch (e: CoreException) {
        empty
    }

    /** Now and the time zone's offset (minutes east of UTC) at a moment. */
    interface Clock {
        fun now(): Long
        fun offsetMinutes(at: Long): Int

        object System : Clock {
            override fun now(): Long = java.lang.System.currentTimeMillis()
            override fun offsetMinutes(at: Long): Int = java.util.TimeZone.getDefault().getOffset(at) / 60_000
        }
    }

    companion object {
        /** Rows read at a time (the first page is what the first frame shows). */
        const val PAGE = 200

        private const val DAY_MS = 86_400_000L

        /** Typing stopped this long: Hearth is searched too. */
        const val SEARCH_AFTER_MS = 300L

        /** A keystroke in a line to the frame that draws it. */
        const val KEY_SPAN = "notes-keystroke"

        /** A row's tap to the note's first frame. */
        const val OPEN_SPAN = "notes-open"

        /** The list's read from the device to its first rows drawn (the
         *  screen starts and ends it: the model has no Android clock). */
        const val LIST_SPAN = "notes-list-first-rows"
    }
}
