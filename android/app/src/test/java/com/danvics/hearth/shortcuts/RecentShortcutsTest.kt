package com.danvics.hearth.shortcuts

import com.danvics.hearth.MainRule
import com.danvics.hearth.StandIn
import com.danvics.hearth.core.FileEntry
import com.danvics.hearth.core.FileList
import com.danvics.hearth.core.OnDevice
import com.danvics.hearth.files.FilesModel
import com.danvics.hearth.files.Opening
import com.danvics.hearth.platform.CoreEvents
import com.danvics.hearth.platform.PinnedShortcuts
import com.danvics.hearth.testCore
import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** The newest file's shortcut: which file has one, what a publish
 *  changes, and a shortcut's file opened by its path. */
class RecentShortcutsTest {
    @get:Rule val main = MainRule()
    @get:Rule val tmp = TemporaryFolder()

    private fun entry(path: String, dir: Boolean = false) = FileEntry(
        id = 1, path = path, parent = FilesModel.parentOf(path), name = path.substringAfterLast('/'), isDir = dir, size = 1,
        mtimeMs = 0, etag = "e", mime = "", favourite = false, shared = "", hasPreview = false, perms = 31, onDevice = OnDevice.NO,
    )

    private val ada = PinnedShortcuts.owner("https://hearth.test", 1)
    private val ben = PinnedShortcuts.owner("https://hearth.test", 2)

    @Test
    fun anIdSaysNothingAndIsOneAccountsOwn() {
        val id = RecentShortcuts.idOf(ada, "/Docs/b.pdf")
        assertEquals(id, RecentShortcuts.idOf(ada, "/Docs/b.pdf"))
        assertTrue(id, Regex("file:[0-9a-f]{32}").matches(id))
        assertTrue(id != RecentShortcuts.idOf(ben, "/Docs/b.pdf"))
        assertTrue(id != RecentShortcuts.idOf(PinnedShortcuts.owner("https://other.test", 1), "/Docs/b.pdf"))
    }

    @Test
    fun onlyTheAccountsOwnComeBackOnTheHomeScreen() {
        val kept = RecentShortcuts.idOf(ada, "/kept.txt")
        val wiped = RecentShortcuts.idOf(ada, "/wiped.txt")
        val gone = RecentShortcuts.idOf(ada, "/gone.txt")
        // An earlier version's id is the path itself: whose is not known.
        val pinned = mapOf(kept to "/kept.txt", wiped to null, gone to null, "file:/old.txt" to "/old.txt")
        val recent = listOf(entry("/wiped.txt"), entry("/kept.txt"), entry("/old.txt"))
        assertEquals(mapOf(kept to "/kept.txt", wiped to "/wiped.txt"), RecentShortcuts.own(pinned, recent, ada))
        assertTrue(RecentShortcuts.own(pinned, recent, ben).isEmpty())
    }

    @Test
    fun theNewestFileHasTheShortcut() {
        // Folders, and what is shared but not in one's files, are passed over.
        val recent = listOf(entry("/Folder", dir = true), entry(""), entry("/Docs/b.pdf"), entry("/c.txt"))
        assertEquals(listOf(RecentShortcuts.Item(RecentShortcuts.idOf(ada, "/Docs/b.pdf"), "/Docs/b.pdf", "b.pdf", 0)), RecentShortcuts.items(recent, ada))
        assertTrue(RecentShortcuts.items(emptyList(), ada).isEmpty())
    }

    @Test
    fun aPublishPushesTheNewestAndRemovesTheRest() {
        val items = RecentShortcuts.items(listOf(entry("/new.txt"), entry("/a.txt")), ada)
        val plan = RecentShortcuts.plan(published = listOf("file:/a.txt", "file:/old.txt"), items = items)
        assertEquals(listOf("/new.txt"), plan.push.map { it.path })
        // An earlier version published four: the others go.
        assertEquals(listOf("file:/a.txt", "file:/old.txt"), plan.remove)
        // Nothing recent (a new account): every shortcut goes.
        assertEquals(listOf("file:/a.txt"), RecentShortcuts.plan(listOf("file:/a.txt"), emptyList()).remove)
    }

    @Test
    fun aShortcutsFileOpensByItsPathAndAMissingOneSaysSo() = runBlocking {
        StandIn().use { s ->
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            val m = withContext(Dispatchers.Main) { FilesModel(core, CoreEvents()) }
            // Listening before the call: neither flow keeps what nobody heard.
            val opened = async(start = CoroutineStart.UNDISPATCHED) { withTimeout(10_000) { m.openings.first() } }
            // /Documents was never listed on this device: read first.
            withContext(Dispatchers.Main) { m.openFileAt("/Documents/Contract.pdf", "File not found") }
            val opening = opened.await()
            // A PDF opens on the native PDF screen.
            assertTrue(opening is Opening.Pdf && opening.entry.path == "/Documents/Contract.pdf")

            val told = async(start = CoroutineStart.UNDISPATCHED) { withTimeout(10_000) { m.messages.first() } }
            withContext(Dispatchers.Main) { m.openFileAt("/Documents/Gone.pdf", "File not found") }
            assertEquals("File not found", told.await())

            // A notification's link by number: the same file, over its folder.
            val id = core.fileEntry("/Documents/Contract.pdf")!!.id
            val byId = async(start = CoroutineStart.UNDISPATCHED) { withTimeout(10_000) { m.openings.first() } }
            withContext(Dispatchers.Main) { m.openId(id, "File not found") }
            assertEquals("/Documents/Contract.pdf", (byId.await() as Opening.Pdf).entry.path)
            assertEquals("/Documents", m.current)
            val gone = async(start = CoroutineStart.UNDISPATCHED) { withTimeout(10_000) { m.messages.first() } }
            withContext(Dispatchers.Main) { m.openId(987_654, "File not found") }
            assertEquals("File not found", gone.await())
        }
    }

    @Test
    fun recentIsToldOnceAtTheStartAndAfterEachRead() = runBlocking {
        StandIn().use { s ->
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            val m = withContext(Dispatchers.Main) { FilesModel(core, CoreEvents()) }
            val told = AtomicInteger()
            val job = launch(Dispatchers.Default) { m.recentRead.collect { told.incrementAndGet() } }
            withTimeout(10_000) { while (told.get() < 1) delay(20) }
            withContext(Dispatchers.Main) { m.refreshHome() }
            withTimeout(10_000) { while (told.get() < 2) delay(20) }
            assertTrue(core.listCount(FileList.RECENT) > 0uL)
            job.cancel()
        }
    }
}
