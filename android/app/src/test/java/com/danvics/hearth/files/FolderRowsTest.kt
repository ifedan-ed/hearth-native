package com.danvics.hearth.files

import com.danvics.hearth.core.FileEntry
import com.danvics.hearth.core.FileSort
import com.danvics.hearth.core.SortKey
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class FolderRowsTest {
    /** A folder of [n] rows that counts the pages read. */
    private class Fake(var n: Int) : FolderReader {
        val pages = mutableListOf<Int>()
        val sorts = mutableListOf<FileSort>()
        override fun count(path: String) = n
        override fun listed(path: String) = true
        override fun page(path: String, sort: FileSort, offset: Int, limit: Int): List<FileEntry> {
            pages += offset
            sorts += sort
            return (offset until minOf(n, offset + limit)).map { entry(it) }
        }
    }

    @Test
    fun readsOnlyThePagesAskedFor() {
        val f = Fake(10_000)
        val rows = FolderRows(f, "/Big", chunk = 100)
        assertEquals(10_000, rows.count)
        assertEquals(0, f.pages.size)
        assertEquals("r0", rows.row(0)?.name)
        assertEquals("r99", rows.row(99)?.name)
        assertEquals("r5000", rows.row(5000)?.name)
        assertEquals(listOf(0, 5000), f.pages)
    }

    @Test
    fun reloadReadsAgain() {
        val f = Fake(3)
        val rows = FolderRows(f, "/", chunk = 100)
        assertEquals("r2", rows.row(2)?.name)
        val g = rows.generation
        f.n = 2
        rows.reload()
        assertEquals(2, rows.count)
        assertEquals(g + 1, rows.generation)
        assertNull(rows.row(2))
        assertEquals(listOf(0, 0), f.pages)
    }

    /** Pages are read in the sort current when they are read: a new sort
     *  and a reload read the folder again in it. */
    @Test
    fun pagesAreReadInTheCurrentSort() {
        val f = Fake(3)
        var sort = FolderRows.BY_NAME
        val rows = FolderRows(f, "/", { sort }, chunk = 100)
        rows.row(0)
        sort = FileSort(SortKey.SIZE, descending = true, foldersFirst = false)
        rows.reload()
        rows.row(0)
        assertEquals(listOf(FolderRows.BY_NAME, sort), f.sorts)
    }

    /** Each page read is told once, as it is read (Files tells the kept
     *  Office page the office documents about to show). */
    @Test
    fun eachPageReadIsToldOnce() {
        val told = mutableListOf<Int>()
        val rows = FolderRows(Fake(250), "/", chunk = 100, onPage = { told += it.size })
        rows.row(0); rows.row(5); rows.row(120); rows.row(0)
        assertEquals(listOf(100, 100), told)
    }
}

private fun entry(i: Int) = FileEntry(
    id = i.toLong(), path = "/r$i", parent = "/", name = "r$i", isDir = false, size = 0, mtimeMs = 0, etag = "", mime = "",
    favourite = false, shared = "", hasPreview = false, perms = 31, onDevice = com.danvics.hearth.core.OnDevice.NO,
)
