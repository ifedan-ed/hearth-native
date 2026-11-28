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
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.platform.CoreEvents
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * The Files area: where the person is (a stack of folders), the selected
 * file, and each folder's rows. Every folder shows its cache at once and
 * is listed on Hearth each time it is opened, on pull to refresh, and
 * redrawn when the core reports its rows changed.
 */
class FilesModel(
    private val core: HearthInterface,
    events: CoreEvents,
    private val reader: FolderReader = CoreFolderReader(core),
) : ViewModel() {
    private val folders = HashMap<String, FolderRows>()
    private val problems = MutableSharedFlow<String>(extraBufferCapacity = 4)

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

    /** The folder shown. */
    val current: String get() = stack.last()

    init {
        viewModelScope.launch { events.folderChanged.collect { folders[it]?.reload() } }
    }

    /** [path]'s rows, read from the store on first use. */
    fun rows(path: String): FolderRows = folders.getOrPut(path) { FolderRows(reader, path) }

    /** A row was tapped: a folder opens, a file is selected. */
    fun open(e: FileEntry) {
        if (e.isDir) {
            Timings.start(firstRowsSpan(e.path))
            stack.add(e.path)
            selected = null
        } else {
            selected = e
        }
    }

    /**
     * Goes to [path] (an opened link): its folders from the root down, as
     * if each were tapped, so back leads up through them. A file is shown
     * selected in its folder. Whether the last part is a folder or a file
     * is read from its folder's cache, or, when that folder was never
     * listed here, from Hearth's listing of it first.
     */
    fun openPath(path: String) {
        val parent = parentOf(path)
        stack.clear()
        stack.addAll(ancestors(parent))
        selected = null
        if (path == ROOT) return
        // The store itself, not the folder's drawn rows: those reload only
        // when the core's change report has come through.
        if (reader.listed(parent)) {
            land(path, parent)
            return
        }
        viewModelScope.launch {
            try {
                withContext(Dispatchers.Default) { core.refreshFolder(parent) }
            } catch (e: CoreException) {
                Log.w(TAG, "open $path", e)
            }
            // Still where the link put the person (nothing tapped since).
            if (current == parent && selected == null) land(path, parent)
        }
    }

    /** The link's last step: into the folder, or the file selected. A
     *  path its folder does not have leaves the folder shown. */
    private fun land(path: String, parent: String) {
        val e = find(parent, path) ?: return
        if (e.isDir) stack.add(e.path) else selected = e
    }

    /** [path]'s row in [parent]'s cache, read a page at a time. */
    private fun find(parent: String, path: String): FileEntry? {
        val n = reader.count(parent)
        var offset = 0
        while (offset < n) {
            reader.page(parent, offset, FIND_PAGE).firstOrNull { it.path == path }?.let { return it }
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
                Log.w(TAG, "refresh $path", e)
                problems.tryEmit(e.words())
            } finally {
                rows.refreshing = false
            }
        }
    }

    companion object {
        /** The person's top folder. */
        const val ROOT = "/"
        private const val FIND_PAGE = 500

        /** The folder holding [path] ("/" for the root's children). */
        fun parentOf(path: String): String = path.substringBeforeLast('/', "").ifEmpty { ROOT }

        /** "/", then each folder down to [folder]: "/", "/A", "/A/B". */
        fun ancestors(folder: String): List<String> {
            val parts = folder.split('/').filter { it.isNotEmpty() }
            return listOf(ROOT) + parts.indices.map { i -> "/" + parts.take(i + 1).joinToString("/") }
        }
        private const val TAG = "hearth.files"

        /** The span from opening [path] to its first rows drawn. */
        fun firstRowsSpan(path: String) = "folder-first-rows $path"
    }
}
