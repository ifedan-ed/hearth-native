package com.danvics.hearth.files

import com.danvics.hearth.MainRule
import com.danvics.hearth.StandIn
import com.danvics.hearth.platform.CoreEvents
import com.danvics.hearth.testCore
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** Following a link's path in Files, against the stand-in. */
class OpenPathTest {
    @get:Rule val main = MainRule()
    @get:Rule val tmp = TemporaryFolder()

    @Test
    fun foldersAndParents() {
        assertEquals("/", FilesModel.parentOf("/Docs"))
        assertEquals("/Docs", FilesModel.parentOf("/Docs/a.pdf"))
        assertEquals(listOf("/"), FilesModel.ancestors("/"))
        assertEquals(listOf("/", "/A", "/A/B"), FilesModel.ancestors("/A/B"))
    }

    @Test
    fun aFolderAndAFileNeverListedBefore() = runBlocking {
        StandIn().use { s ->
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            val m = withContext(Dispatchers.Main) { FilesModel(core, CoreEvents()) }

            withContext(Dispatchers.Main) { m.openPath("/Documents/Letters") }
            until { withContext(Dispatchers.Main) { m.stack.toList() } == listOf("/", "/Documents", "/Documents/Letters") }

            withContext(Dispatchers.Main) { m.openPath("/Documents/Contract.pdf") }
            // /Documents is cached now: the file is selected at once.
            val (stack, selected) = withContext(Dispatchers.Main) { m.stack.toList() to m.selected?.name }
            assertEquals(listOf("/", "/Documents"), stack)
            assertEquals("Contract.pdf", selected)

            withContext(Dispatchers.Main) { m.openPath("/Nowhere/x") }
            until { withContext(Dispatchers.Main) { m.stack.toList() } == listOf("/", "/Nowhere") }
            assertNull(withContext(Dispatchers.Main) { m.selected })
        }
    }

    private suspend fun until(ok: suspend () -> Boolean) = withTimeout(10_000) {
        while (!ok()) kotlinx.coroutines.delay(50)
    }
}
