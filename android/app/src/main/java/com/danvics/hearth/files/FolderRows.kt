package com.danvics.hearth.files

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.danvics.hearth.core.FileEntry
import com.danvics.hearth.core.FileSort
import com.danvics.hearth.core.HearthInterface

/** The cached folder as the core's store has it: synchronous and paged. */
interface FolderReader {
    /** Rows in the folder (0 when never listed). */
    fun count(path: String): Int

    /** Whether the folder was ever listed on this device. */
    fun listed(path: String): Boolean

    /** Rows [offset] to [offset] + [limit] in [sort]'s order. */
    fun page(path: String, sort: FileSort, offset: Int, limit: Int): List<FileEntry>
}

/** [FolderReader] over the core; an ended session reads as an empty
 *  folder (CoreListReader, [ended]). */
class CoreFolderReader(private val core: HearthInterface) : FolderReader {
    override fun count(path: String) = ended(0) { core.folderCount(path).toInt() }
    override fun listed(path: String) = ended(false) { core.folderListed(path) }
    override fun page(path: String, sort: FileSort, offset: Int, limit: Int) =
        ended(emptyList()) { core.folderPage(path, sort, offset.toULong(), limit.toULong()) }
}

/**
 * One folder's rows for a lazy list: the count first, then pages of
 * [chunk] rows read from the store when the list first asks for a row in
 * them. A folder of 10,000 entries never crosses from the core whole (plan
 * 2.2): opening it reads its count and one page.
 *
 * Reads happen on the main thread, during composition: they are small
 * SQLite reads (plan 2.2: synchronous and paged so the first frame has
 * rows). [reload] drops the pages and bumps [generation], which every
 * [row] read observes, so the list redraws from the store. The rows come
 * in the order [sort] names when each page is read (the core orders them,
 * from an index per sort); Files reloads every folder when it changes.
 */
class FolderRows(
    private val reader: FolderReader,
    val path: String,
    private val sort: () -> FileSort = { BY_NAME },
    private val chunk: Int = CHUNK,
    /** Each page as it is read (what the list is about to show). */
    private val onPage: (List<FileEntry>) -> Unit = {},
) {
    private val pages = HashMap<Int, List<FileEntry>>()

    /** Rows in the folder. */
    var count by mutableIntStateOf(0)
        private set

    /** The folder was listed on this device at least once. */
    var listed by mutableStateOf(false)
        private set

    /** A listing from Hearth is under way. */
    var refreshing by mutableStateOf(false)

    /** Bumped on each reload; [row] reads it so a reload redraws. */
    var generation by mutableIntStateOf(0)
        private set

    init {
        reload()
    }

    /** Reads the folder from the store again. */
    fun reload() {
        pages.clear()
        count = reader.count(path)
        listed = reader.listed(path)
        generation++
    }

    /** Row [index], or null past the end (the store changed under the list). */
    fun row(index: Int): FileEntry? {
        @Suppress("UNUSED_VARIABLE")
        val g = generation
        val page = index / chunk
        val rows = pages.getOrPut(page) { reader.page(path, sort(), page * chunk, chunk).also(onPage) }
        return rows.getOrNull(index % chunk)
    }

    companion object {
        /** Rows per read: a screen and a half on a tall phone, so the
         *  first frame of a folder reads one page. */
        const val CHUNK = 40

        /** By name, folders first: Files' first order, and the one the
         *  system's file browsers and the pickers are given. */
        val BY_NAME = FileSort(com.danvics.hearth.core.SortKey.NAME, descending = false, foldersFirst = true)
    }
}
