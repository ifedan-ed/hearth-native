package com.danvics.hearth.transfers

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File

/** A save to Downloads waits in a file whose path Hearth has no say in. */
class SavesTest {
    @get:Rule val tmp = TemporaryFolder()

    @Test
    fun aSaveWaitsDirectlyInsideTheSaveFolderUnderANameOfDigits() {
        val first = Saves.place(tmp.root)
        val second = Saves.place(tmp.root)
        assertEquals(File(tmp.root, "save").canonicalFile, first.canonicalFile.parentFile)
        assertTrue(first.name, first.name.all { it.isDigit() })
        assertNotEquals("each save has its own file", first, second)
    }
}
