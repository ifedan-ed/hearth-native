package com.danvics.hearth.talk

import com.danvics.hearth.talk.platform.OpenedFiles
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** A received file's name, which its sender chose, never leads out of the
 *  folder it is opened from. */
class OpenedFilesTest {
    @get:Rule val folder = TemporaryFolder()

    @Test fun aNameNeverLeavesTheFolder() {
        val cache = folder.newFolder("cache")
        val opened = File(cache, "opened").canonicalFile
        for (name in listOf(
            "../../files/talk/store.sqlite", "../x", "..", ".", "", "/", "/etc/hosts", "a/../../b", "..\\..\\x", "x/..", "x/.",
            "\u0000", "..\u0000", ".\u0007.", " .. ", "a/ ../..", "\n", "x".repeat(4000), "../".repeat(500) + "y",
        )) {
            val out = OpenedFiles.place(cache, name)
            assertEquals("\"${name.take(40)}\"", opened, out.canonicalFile.parentFile)
            // And a file can be made there under that name.
            out.parentFile!!.mkdirs()
            out.writeText("x")
            assertTrue(out.isFile)
        }
        assertEquals(listOf("opened"), cache.list()!!.toList())
        assertEquals(listOf("cache"), folder.root.list()!!.toList())
    }

    @Test fun anOrdinaryNameStays() {
        assertEquals("Budget 2026.xlsx", OpenedFiles.plain("Budget 2026.xlsx"))
        assertEquals("Café – menü.pdf", OpenedFiles.plain("Café – menü.pdf"))
        assertEquals("..notes.txt", OpenedFiles.plain("..notes.txt"))
        assertEquals("store.sqlite", OpenedFiles.plain("../../files/store.sqlite"))
        assertTrue(OpenedFiles.plain("x".repeat(300) + ".pdf").endsWith(".pdf"))
    }
}
