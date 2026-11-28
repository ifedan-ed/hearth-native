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
        private const val TAG = "hearth.files"

        /** The span from opening [path] to its first rows drawn. */
        fun firstRowsSpan(path: String) = "folder-first-rows $path"
    }
}
