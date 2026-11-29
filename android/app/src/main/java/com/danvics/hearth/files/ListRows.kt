package com.danvics.hearth.files

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.danvics.hearth.core.FileList
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.ListEntry

/** A list's rows as the core's store has them: synchronous and paged. */
interface ListReader {
    fun known(list: FileList): Boolean
    fun count(list: FileList): Int
    fun page(list: FileList, offset: Int, limit: Int): List<ListEntry>
}

/** [ListReader] over the core. */
class CoreListReader(private val core: HearthInterface) : ListReader {
    override fun known(list: FileList) = core.listKnown(list)
    override fun count(list: FileList) = core.listCount(list).toInt()
    override fun page(list: FileList, offset: Int, limit: Int) = core.listPage(list, offset.toULong(), limit.toULong())
}

/**
 * One list's rows for a lazy list (favourites, recent, shared, the search
 * on Hearth): the count, then pages read when first drawn, as
 * [FolderRows] reads a folder.
 */
class ListRows(private val reader: ListReader, val list: FileList, private val chunk: Int = FolderRows.CHUNK) {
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
        return pages.getOrPut(page) { reader.page(list, page * chunk, chunk) }.getOrNull(index % chunk)
    }
}
