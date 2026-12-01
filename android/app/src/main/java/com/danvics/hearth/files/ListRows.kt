package com.danvics.hearth.files

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.FileList
import com.danvics.hearth.core.FileSort
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.ListEntry

/** A list's rows as the core's store has them: synchronous and paged. */
interface ListReader {
    fun known(list: FileList): Boolean
    fun count(list: FileList): Int
    /** A page in [sort]'s order (null: Hearth's, as Home's recent files). */
    fun page(list: FileList, sort: FileSort?, offset: Int, limit: Int): List<ListEntry>
}

/** [ListReader] over the core. Once the session has ended (signed out,
 *  the device wiped) the store is gone: a screen still drawing in that
 *  moment reads an empty list, and the shell then leaves for sign-in. */
class CoreListReader(private val core: HearthInterface) : ListReader {
    override fun known(list: FileList) = ended(false) { core.listKnown(list) }
    override fun count(list: FileList) = ended(0) { core.listCount(list).toInt() }
    override fun page(list: FileList, sort: FileSort?, offset: Int, limit: Int) =
        ended(emptyList()) { core.listPage(list, sort, offset.toULong(), limit.toULong()) }
}

/** [read], or [empty] when the session has ended under it. */
internal inline fun <T> ended(empty: T, read: () -> T): T = try {
    read()
} catch (e: CoreException.SignedOut) {
    empty
} catch (e: CoreException.Wiped) {
    empty
}

/**
 * One list's rows for a lazy list (favourites, recent, shared, the search
 * on Hearth): the count, then pages read when first drawn, as
 * [FolderRows] reads a folder, in [sort]'s order.
 */
class ListRows(
    private val reader: ListReader,
    val list: FileList,
    private val sort: () -> FileSort?,
    private val chunk: Int = FolderRows.CHUNK,
    /** Each page as it is read (what the list is about to show). */
    private val onPage: (List<ListEntry>) -> Unit = {},
) {
    private val pages = HashMap<Int, List<ListEntry>>()

    var count by mutableIntStateOf(0)
        private set

    /** Read from Hearth on this device at least once. */
    var known by mutableStateOf(false)
        private set

    var refreshing by mutableStateOf(false)

    var generation by mutableIntStateOf(0)
        private set

    init {
        reload()
    }

    fun reload() {
        pages.clear()
        count = reader.count(list)
        known = reader.known(list)
        generation++
    }

    fun row(index: Int): ListEntry? {
        @Suppress("UNUSED_VARIABLE")
        val g = generation
        val page = index / chunk
        return pages.getOrPut(page) { reader.page(list, sort(), page * chunk, chunk).also(onPage) }.getOrNull(index % chunk)
    }
}
