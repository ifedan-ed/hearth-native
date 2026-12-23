package com.danvics.hearth.files

import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.danvics.hearth.app.Timings
import com.danvics.hearth.app.words
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.FileEntry
import com.danvics.hearth.core.TrashEntry
import com.danvics.hearth.core.FileList
import com.danvics.hearth.core.FileSort
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.SortScope
import com.danvics.hearth.core.TransferKind
import com.danvics.hearth.core.TransferState
import kotlinx.coroutines.flow.StateFlow
import com.danvics.hearth.platform.CoreEvents
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * The Files area: the place shown (one's folders, Recent, Favourites,
 * Shared, Offline), where the person is in their folders (a stack), the
 * selected file, each folder's and list's rows, a search, the sort, and
 * what the person does to items. The sort is the core's (kept in the
 * account's store on this device): one for every list but Recent, which
 * has its own, newest first; changing it reads every list again. Every folder and list shows its cache at once and
 * is read from Hearth each time it is opened, on pull to refresh, and
 * redrawn when the core reports its rows changed.
 *
 * What needs the platform (Downloads, the pickers' files, background
 * work) goes through [platform]; opening a file is handed to the screen
 * as an [Opening].
 */
class FilesModel(
    val core: HearthInterface,
    events: CoreEvents,
    private val reader: FolderReader = CoreFolderReader(core),
    private val platform: FilesPlatform = FilesPlatform.None,
    private val listReader: ListReader = CoreListReader(core),
) : ViewModel() {
    private val folders = HashMap<String, FolderRows>()
    private val lists = HashMap<FileList, ListRows>()
    /** Home's lists, in Hearth's own order (the newest recent files). */
    private val homeLists = HashMap<FileList, ListRows>()
    private val problems = MutableSharedFlow<String>(extraBufferCapacity = 4)
    private val opening = MutableSharedFlow<Opening>(extraBufferCapacity = 4)
    private val recent = MutableSharedFlow<Unit>(replay = 1, onBufferOverflow = BufferOverflow.DROP_OLDEST).apply { tryEmit(Unit) }
    private var searching: Job? = null

    /** The place shown. */
    var place by mutableStateOf(Place.MyFiles)
        private set

    /** The order of every list but Recent (folders, Favourites, Shared,
     *  Offline, the search). */
    var filesSort by mutableStateOf(ended(FolderRows.BY_NAME) { core.filesSort(SortScope.FILES) })
        private set

    /** Recent's order (newest first until the person picks another). */
    var recentSort by mutableStateOf(ended(FolderRows.BY_NAME) { core.filesSort(SortScope.RECENT) })
        private set

    /** The sort the place shown uses: what the sort menu shows and sets. */
    val sort: FileSort get() = if (place == Place.Recent && query == null) recentSort else filesSort

    /** Kept files downloading or waiting: the transfer's id and size, by
     *  path, for a row's progress (read again when the transfers change). */
    var downloads by mutableStateOf<Map<String, Pair<Long, Long>>>(emptyMap())
        private set

    /** Bytes done of each transfer under way (the core's progress). */
    val progress: StateFlow<Map<Long, Long>> = events.progress

    /** [e]'s download when it is a kept file on its way, for its row. */
    fun fetchOf(e: FileEntry): Fetch? = downloads[e.path]?.let { (id, size) -> Fetch(id, size, progress) }

    /** The search typed (null: no search open). */
    var query by mutableStateOf<String?>(null)
        private set

    /** What the device's cache finds for [query], at once. */
    var foundHere by mutableStateOf<List<FileEntry>>(emptyList())
        private set

    /** What is kept offline (the Offline place). */
    var kept by mutableStateOf<List<FileEntry>>(emptyList())
        private set

    /** A file being fetched to open (its path). */
    var fetching by mutableStateOf<String?>(null)
        private set

    /** Files opened or shared: for the screen to hand to Android. */
    val openings: SharedFlow<Opening> = opening.asSharedFlow()

    /** The open folders, root first. */
    val stack = mutableStateListOf(ROOT)

    /** The file whose details are shown. */
    var selected by mutableStateOf<FileEntry?>(null)
        private set

    /** The last listing found Hearth unreachable. */
    var offline by mutableStateOf(false)
        private set

    /** Hearth's refusals, for a snackbar. */
    val messages: SharedFlow<String> = problems.asSharedFlow()

    /** Recent as the device holds it may have changed: once for what the
     *  store has at the start, then each time it was read again from
     *  Hearth (the launcher's shortcuts to the recent files follow). A
     *  late or slow collector gets the latest only. */
    val recentRead: SharedFlow<Unit> = recent.asSharedFlow()

    /** The folder shown. */
    val current: String get() = stack.last()

    init {
        viewModelScope.launch {
            events.folderChanged.collect {
                folders[it]?.reload()
                // A change anywhere may show in a list (a favourite, a move).
                lists.values.forEach(ListRows::reload)
                homeLists.values.forEach(ListRows::reload)
                if (place == Place.Offline) readKept()
                query?.let(::searchHere)
            }
        }
        // A finished download changes a row's on-device mark.
        viewModelScope.launch {
            events.transfersChanged.collect {
                readDownloads()
                folders[current]?.reload()
                if (place == Place.Offline) readKept()
            }
        }
        readDownloads()
    }

    /** Picks the sort of the place shown; every list is read again in it,
     *  and the core keeps it for the next start. */
    fun setSort(s: FileSort) {
        val scope = if (place == Place.Recent && query == null) SortScope.RECENT else SortScope.FILES
        if (scope == SortScope.RECENT) recentSort = s else filesSort = s
        call { core.setFilesSort(scope, s) }
        folders.values.forEach(FolderRows::reload)
        lists.values.forEach(ListRows::reload)
        if (place == Place.Offline) readKept()
        query?.let(::searchHere)
    }

    private fun readDownloads() {
        downloads = ended(emptyList()) { core.transfers() }
            .filter { it.kind == TransferKind.DOWNLOAD && it.state == TransferState.QUEUED && it.purpose == "keep" }
            .associate { it.remote to (it.id to it.size) }
    }

    /** [path]'s rows, read from the store on first use. */
    fun rows(path: String): FolderRows = folders.getOrPut(path) { FolderRows(reader, path, { filesSort }, onPage = ::shown) }

    /** [list]'s rows in Files (in the sort), read from the store on first use. */
    fun listRows(list: FileList): ListRows = lists.getOrPut(list) {
        ListRows(listReader, list, { if (list == FileList.RECENT) recentSort else filesSort }, onPage = { page -> shown(page.map { it.entry }) })
    }

    /** [list]'s rows for Home, in Hearth's order. */
    fun homeRows(list: FileList): ListRows = homeLists.getOrPut(list) {
        ListRows(listReader, list, { null }, onPage = { page -> shown(page.map { it.entry }) })
    }

    /** Told the names of the office documents a list is about to show (the
     *  shell readies Hearth Office for them: KeptOffice.prepare). */
    var officeShown: (List<String>) -> Unit = {}

    private fun shown(page: List<FileEntry>) {
        val names = page.filter { WebKind.of(it) == WebKind.Office }.map { it.name }
        if (names.isNotEmpty()) officeShown(names)
    }

    /** Shows [p], read again from Hearth. */
    fun show(p: Place) {
        place = p
        selected = null
        refreshPlace()
    }

    /** Reads Home's lists (Recent, Favourites) from Hearth, whatever
     *  place Files shows. */
    fun refreshHome() {
        refreshList(FileList.RECENT)
        refreshList(FileList.FAVOURITES)
    }

    /** Files shows one's folders at [path] (Home's folder rows, the
     *  search's), the place switched to My files. */
    fun showFolder(path: String) {
        place = Place.MyFiles
        search(null)
        openPath(path)
    }

    /** Reads the place shown from Hearth (a list) or the device (Offline). */
    fun refreshPlace() {
        when {
            place == Place.MyFiles -> refresh(current)
            place == Place.Offline -> readKept()
            place == Place.Trash -> readTrash()
            else -> refreshList(place.list!!)
        }
    }

    private fun refreshList(list: FileList) {
        val rows = listRows(list)
        if (rows.refreshing) return
        rows.refreshing = true
        viewModelScope.launch {
            call { withContext(Dispatchers.Default) { core.refreshList(list) } }
            rows.reload()
            homeLists[list]?.reload()
            rows.refreshing = false
            if (list == FileList.RECENT) recent.tryEmit(Unit)
        }
    }

    private fun readKept() {
        kept = try {
            core.keptItems(filesSort)
        } catch (e: CoreException) {
            emptyList()
        }
    }

    /** Opens the search ("" to start one), or closes it (null). */
    fun search(q: String?) {
        query = q
        searching?.cancel()
        if (q.isNullOrBlank()) {
            foundHere = emptyList()
            return
        }
        searchHere(q)
        // Hearth's answer once typing pauses.
        searching = viewModelScope.launch {
            delay(SEARCH_PAUSE_MS)
            val rows = listRows(FileList.SEARCH)
            rows.refreshing = true
            call { withContext(Dispatchers.Default) { core.searchHearth(q) } }
            rows.reload()
            rows.refreshing = false
        }
    }

    private fun searchHere(q: String) {
        foundHere = if (q.isBlank()) emptyList() else try {
            core.searchHere(q, filesSort, SEARCH_HERE.toULong())
        } catch (e: CoreException) {
            emptyList()
        }
    }

    /** Opens a file: a PDF on the PDF screen, a book in the native
     *  reader, an office or Typst document as Hearth's web screen,
     *  anything else from its copy on the device (fetched first when it
     *  has none). */
    fun openFile(e: FileEntry) {
        when (WebKind.of(e)) {
            WebKind.Pdf -> opening.tryEmit(Opening.Pdf(e))
            WebKind.Book -> opening.tryEmit(Opening.Book(e))
            WebKind.Office, WebKind.Typst -> WebKind.path(e)?.let { opening.tryEmit(Opening.Web(it, e.name)) }
            null -> when {
                Opening.isSvg(e) -> fetch(e) { Opening.Svg(e, it) }
                Opening.isText(e) -> fetch(e) { Opening.Text(e, it) }
                else -> fetch(e) { Opening.View(e, it) }
            }
        }
    }

    /** Opens a document just made (New, Open in Hearth): as openFile, a
     *  Typst one in its editor rather than on its pages. */
    fun openMade(e: FileEntry) {
        val web = WebKind.madePath(e) ?: return openFile(e)
        opening.tryEmit(Opening.Web(web, e.name))
    }

    /**
     * Opens the file at [path] from outside its list (a launcher's
     * shortcut to a recent file): its row on the device, read from Hearth
     * with its folder first when the device never listed that folder. A
     * path with no file there says [notFound].
     */
    fun openFileAt(path: String, notFound: String) {
        viewModelScope.launch {
            var missing = false
            val e = call {
                withContext(Dispatchers.Default) {
                    val parent = parentOf(path)
                    if (!reader.listed(parent)) core.refreshFolder(parent)
                    core.fileEntry(path).also { missing = it == null }
                }
            }
            when {
                e != null && !e.isDir -> openFile(e)
                missing -> problems.tryEmit(notFound)
            }
        }
    }

    /** Hands a file to another app through Android's share sheet. */
    fun sendFile(e: FileEntry) = fetch(e) { Opening.Send(e, it) }

    private fun fetch(e: FileEntry, then: (String) -> Opening) {
        if (fetching != null) return
        fetching = e.path
        viewModelScope.launch {
            call { withContext(Dispatchers.Default) { core.openFile(e.path) } }?.let { opening.tryEmit(then(it.local)) }
            fetching = null
        }
    }

    fun rename(e: FileEntry, name: String) = act { core.rename(e.path, name) }

    fun moveInto(e: FileEntry, dir: String) = act { core.moveInto(e.path, dir) }

    /** Copies [e] into [dir] on Hearth (beside itself: "<name> copy"). */
    fun copyInto(e: FileEntry, dir: String) = act { core.copyInto(e.path, dir) }

    /** Hearth's trash as last read (the Trash place); null until the
     *  first answer. Nothing of it is kept on the device. */
    var trash by mutableStateOf<List<TrashEntry>?>(null)
        private set

    /** The trash is being read. */
    var trashRefreshing by mutableStateOf(false)
        private set

    private fun readTrash() {
        if (trashRefreshing) return
        trashRefreshing = true
        viewModelScope.launch {
            call { withContext(Dispatchers.Default) { core.trashItems() } }?.let { trash = it }
            trashRefreshing = false
        }
    }

    /** One change to the trash, then the trash read again. */
    private fun inTrash(change: suspend () -> Unit) {
        viewModelScope.launch {
            call { withContext(Dispatchers.Default) { change() } }
            readTrash()
        }
    }

    /** Puts [t] back where it was. */
    fun restore(t: TrashEntry) = inTrash { core.trashRestore(t.id) }

    /** Deletes [t] for good. */
    fun deleteForever(t: TrashEntry) = inTrash { core.trashDelete(t.id) }

    /** Deletes everything in the trash for good. */
    fun emptyTrash() = inTrash { core.trashEmpty() }

    fun delete(e: FileEntry) = act {
        core.delete(e.path)
        if (selected?.path == e.path) selected = null
    }

    fun favourite(e: FileEntry, on: Boolean) {
        viewModelScope.launch {
            call { withContext(Dispatchers.Default) { core.setFavourite(e.path, on) } } ?: return@launch
            if (selected?.path == e.path) selected = e.copy(favourite = on)
            // Favourites (the place, and Home's list) shows it at once:
            // the device's list is read again (one unmarked is gone from
            // it), then Hearth's (one marked is in it). Unmarked from
            // within Favourites, the row used to stay until the place was
            // opened again.
            lists[FileList.FAVOURITES]?.reload()
            homeLists[FileList.FAVOURITES]?.reload()
            refreshList(FileList.FAVOURITES)
        }
    }

    /** Keeps [e] offline (or lets it go); the fetching runs in the background. */
    fun keep(e: FileEntry, on: Boolean) {
        call { core.keepOffline(e.path, on) }
        if (on) platform.catchUp()
        if (place == Place.Offline) readKept()
        if (selected?.path == e.path) selected = core.fileEntry(e.path)
    }

    /** Saves a copy in the device's Downloads. */
    fun download(e: FileEntry) = platform.saveToDownloads(e)

    /** Makes a folder [name] in [into] (the folder shown, unless Home or
     *  the New button names another). */
    fun newFolder(name: String, into: String = current) = act { core.makeFolder(into, name) }

    /** Adds a share given to one to one's files. */
    fun addToMyFiles(shareId: Long) = act { core.addToMyFiles(shareId) }

    /** Uploads files the pickers handed (copied into staging first) into
     *  [into]. */
    fun upload(uris: List<android.net.Uri>, into: String = current) {
        val dir = into
        viewModelScope.launch { call { withContext(Dispatchers.IO) { platform.upload(uris, dir) } } }
    }

    /** New text file: an empty "Text.txt" (the web's name; "Text (2).txt"
     *  when taken, Hearth's rule) made in [into] on Hearth now, then open
     *  in the text editor. */
    fun newTextFile(into: String = current) {
        viewModelScope.launch {
            val made = call {
                withContext(Dispatchers.IO) {
                    val staged = com.danvics.hearth.transfers.Uploads.stage(core, NEW_TEXT)
                    staged.writeBytes(ByteArray(0))
                    core.officeImport(staged.path, into, NEW_TEXT)
                }
            } ?: return@launch
            fetch(made) { Opening.Text(made, it, editing = true) }
        }
    }

    /** The text editor's words saved as an edit of [e] (sent in the
     *  background, as every edit is). */
    fun saveText(e: FileEntry, text: String) = act {
        withContext(Dispatchers.IO) {
            val draft = com.danvics.hearth.transfers.Uploads.stage(core, e.name)
            draft.writeText(text)
            platform.saveEdit(e.path, draft)
        }
    }

    /** Uploads a file already in staging (the camera's picture). */
    fun uploadStaged(file: java.io.File, name: String, into: String = current) {
        call { platform.uploadStaged(file, into, name) }
    }

    /** Runs [block] for the session's life, not a screen's (a scan saved
     *  after its dialog has closed); a refusal or a file that cannot be
     *  read goes to the snackbar. */
    fun background(block: suspend () -> Unit) {
        viewModelScope.launch {
            try {
                call { block() }
            } catch (e: java.io.IOException) {
                problems.tryEmit(e.message.orEmpty())
            }
        }
    }

    /** Runs [block] on the core, its refusals to the snackbar. */
    private fun act(block: suspend () -> Unit) {
        viewModelScope.launch { call { withContext(Dispatchers.Default) { block() } } }
    }

    private inline fun <T> call(block: () -> T): T? = try {
        block().also { offline = false }
    } catch (e: CoreException.Offline) {
        offline = true
        null
    } catch (e: CoreException.SignedOut) {
        null
    } catch (e: CoreException) {
        Log.w(TAG, "files", e)
        problems.tryEmit(e.words())
        null
    } catch (e: java.io.IOException) {
        // A picked file that could not be read (Uploads.queueAll).
        Log.w(TAG, "files", e)
        problems.tryEmit(e.message.orEmpty())
        null
    }

    /** A row was tapped: a folder opens (in one's folders, wherever it
     *  was found), a file is selected. */
    fun open(e: FileEntry) {
        if (e.isDir && (place != Place.MyFiles || query != null)) {
            if (e.path.isEmpty()) return
            place = Place.MyFiles
            search(null)
            openPath(e.path)
            return
        }
        when {
            e.isDir -> {
                Timings.start(firstRowsSpan(e.path))
                stack.add(e.path)
                selected = null
            }
            // Shared with one and not in one's files yet: its details,
            // which offer Add to My files.
            e.path.isEmpty() -> selected = e
            // A file opens (Office, the PDF app, the reader, or Android's
            // viewer), as a tap does in OneDrive; its details are in its
            // sheet (Action.Details).
            else -> openFile(e)
        }
    }

    /** Shows [e]'s details (beside the list on a tablet, over it on a phone). */
    fun details(e: FileEntry) {
        selected = e
    }

    /**
     * Goes to [path] (an opened link): its folders from the root down, as
     * if each were tapped, so back leads up through them. A file opens
     * over its folder as a tap on its row opens it (in its viewer: the PDF
     * screen, Office, the reader, Android's viewer), as Hearth's web opens
     * a link to a file; a Copilot card's Open is such a link. Whether the
     * last part is a folder or a file is read from its folder's cache,
     * or, when that folder was never listed here or lacks it, from
     * Hearth's listing of it first.
     */
    fun openPath(path: String) {
        val parent = parentOf(path)
        stack.clear()
        stack.addAll(ancestors(parent))
        selected = null
        if (path == ROOT) return
        // The store itself, not the folder's drawn rows: those reload only
        // when the core's change report has come through. A path the
        // listed folder lacks may be new there (a file the Copilot just
        // wrote): the folder is read again first.
        if (reader.listed(parent) && find(parent, path) != null) {
            land(path, parent)
            return
        }
        viewModelScope.launch {
            try {
                withContext(Dispatchers.Default) { core.refreshFolder(parent) }
            } catch (e: CoreException) {
                Log.w(TAG, "open", e)
            }
            // Still where the link put the person (nothing tapped since).
            if (current == parent && selected == null) land(path, parent)
        }
    }

    /** Follows a link by number: the file [id], wherever it is now, as
     *  [openPath]. One that is gone says [notFound]. */
    fun openId(id: Long, notFound: String) {
        viewModelScope.launch {
            var gone = false
            val path = call { core.filePathById(id).also { gone = it == null } }
            if (gone) problems.tryEmit(notFound) else if (path != null) openPath(path)
        }
    }

    /** The link's last step: into the folder, or the file opened. A
     *  path its folder does not have leaves the folder shown. */
    private fun land(path: String, parent: String) {
        val e = find(parent, path) ?: return
        if (e.isDir) stack.add(e.path) else openFile(e)
    }

    /** [path]'s row in [parent]'s cache, read a page at a time. */
    private fun find(parent: String, path: String): FileEntry? {
        val n = reader.count(parent)
        var offset = 0
        while (offset < n) {
            reader.page(parent, FolderRows.BY_NAME, offset, FIND_PAGE).firstOrNull { it.path == path }?.let { return it }
            offset += FIND_PAGE
        }
        return null
    }

    /** Whether [back] has somewhere to go. */
    fun canGoBack(wide: Boolean): Boolean = (!wide && selected != null) || stack.size > 1

    /**
     * Back: on a phone a file's details close first; on a tablet, where
     * they sit beside the list, back goes up a folder.
     */
    fun back(wide: Boolean) {
        if (!wide && selected != null) {
            selected = null
        } else if (stack.size > 1) {
            stack.removeAt(stack.lastIndex)
            selected = null
        }
    }

    /** The folder on screen ([path], or none): while the app is in front,
     *  the core lists it again whenever Hearth says files changed, and the
     *  rows come back through folder_changed. */
    fun watch(path: String?) = core.filesWatch(WATCH_OWNER, listOfNotNull(path))

    /** Lists [path] on Hearth; the core's observer redraws what changed. */
    fun refresh(path: String) {
        val rows = rows(path)
        if (rows.refreshing) return
        rows.refreshing = true
        viewModelScope.launch {
            try {
                // Off the main thread, so a folder opening is not slowed by it.
                withContext(Dispatchers.Default) { core.refreshFolder(path) }
                // A first listing of an empty folder changes no row, so the
                // core reports no change; the folder is listed all the same.
                if (!rows.listed) rows.reload()
                offline = false
            } catch (e: CoreException.Offline) {
                offline = true
            } catch (e: CoreException.SignedOut) {
                // The core told the session; sign-in follows.
            } catch (e: CoreException) {
                Log.w(TAG, "refresh", e)
                problems.tryEmit(e.words())
            } finally {
                rows.refreshing = false
            }
        }
    }

    companion object {
        /** The app's screens' name for their folders, to the core (the
         *  documents provider names its own). */
        const val WATCH_OWNER = "app"

        /** The person's top folder. */
        const val ROOT = "/"
        private const val FIND_PAGE = 500
        /** A new text file's name, as the web's New text file names one. */
        const val NEW_TEXT = "Text.txt"

        /** The folder holding [path] ("/" for the root's children). */
        fun parentOf(path: String): String = path.substringBeforeLast('/', "").ifEmpty { ROOT }

        /** "/", then each folder down to [folder]: "/", "/A", "/A/B". */
        fun ancestors(folder: String): List<String> {
            val parts = folder.split('/').filter { it.isNotEmpty() }
            return listOf(ROOT) + parts.indices.map { i -> "/" + parts.take(i + 1).joinToString("/") }
        }
        private const val TAG = "hearth.files"
        private const val SEARCH_PAUSE_MS = 350L
        private const val SEARCH_HERE = 50

        /** The span from opening [path] to its first rows drawn. */
        fun firstRowsSpan(path: String) = "folder-first-rows $path"
    }
}
