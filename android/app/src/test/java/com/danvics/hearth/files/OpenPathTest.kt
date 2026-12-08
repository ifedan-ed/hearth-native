package com.danvics.hearth.files

import com.danvics.hearth.MainRule
import com.danvics.hearth.StandIn
import com.danvics.hearth.platform.CoreEvents
import com.danvics.hearth.testCore
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.onSubscription
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** Following a link's path in Files, against the stand-in: a folder
 *  opens, a file opens in its viewer over its folder. */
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

            // A file opens over its folder (a Copilot card's Open), never
            // as a folder of its own: /Documents is cached now, so at once.
            val subscribed = CompletableDeferred<Unit>()
            val opened = CompletableDeferred<Opening>()
            val watching = launch(Dispatchers.Default) {
                m.openings.onSubscription { subscribed.complete(Unit) }.collect { opened.complete(it) }
            }
            subscribed.await()
            withContext(Dispatchers.Main) { m.openPath("/Documents/Contract.pdf") }
            val o = withTimeout(10_000) { opened.await() }
            watching.cancel()
            assertTrue("opened $o", o is Opening.Pdf && o.entry.name == "Contract.pdf")
            val (stack, selected) = withContext(Dispatchers.Main) { m.stack.toList() to m.selected }
            assertEquals(listOf("/", "/Documents"), stack)
            assertNull(selected)

            withContext(Dispatchers.Main) { m.openPath("/Nowhere/x") }
            until { withContext(Dispatchers.Main) { m.stack.toList() } == listOf("/", "/Nowhere") }
            assertNull(withContext(Dispatchers.Main) { m.selected })
        }
    }

    private suspend fun until(ok: suspend () -> Boolean) = withTimeout(10_000) {
        while (!ok()) kotlinx.coroutines.delay(50)
    }
}
