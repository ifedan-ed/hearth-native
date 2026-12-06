package com.danvics.hearth.transfers

import com.danvics.hearth.StandIn
import com.danvics.hearth.core.TransferKind
import com.danvics.hearth.testCore
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** What another app wrote to a document is never thrown away. */
class SaveDraftTest {
    @get:Rule val tmp = TemporaryFolder()

    @Test
    fun anEditTheCoreTakesIsItsOwnAndTheDraftGoes() = runBlocking {
        StandIn().use { s ->
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            core.refreshFolder("/")
            val draft = Uploads.stage(core, "Welcome.txt").apply { writeText("edited") }
            val id = Uploads.saveDraft(core, "/Welcome.txt", draft)
            assertFalse("the core has its own copy of the bytes", draft.exists())
            core.runTransfers(10_000u, listOf(id))
            assertEquals("edited", java.io.File(core.openFile("/Welcome.txt").local).readText())
        }
    }

    /** The file is not known on the device (never listed, or gone): saveEdit refuses, and the draft was once deleted. */
    @Test
    fun aDraftTheCoreCannotTakeAsAnEditIsQueuedAsAFile() = runBlocking {
        StandIn().use { s ->
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            val draft = Uploads.stage(core, "Gone.txt").apply { writeText("still here") }
            val id = Uploads.saveDraft(core, "/Gone.txt", draft)
            assertTrue("the draft is what the upload sends", draft.exists())
            val t = core.transfers().single { it.id == id }
            assertEquals(TransferKind.UPLOAD to "/Gone.txt", t.kind to t.remote)
            core.runTransfers(10_000u, listOf(id))
            core.refreshFolder("/")
            assertEquals("still here", java.io.File(core.openFile("/Gone.txt").local).readText())
        }
    }
}
