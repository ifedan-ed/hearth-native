package com.danvics.hearth.shortcuts

import com.danvics.hearth.MainRule
import com.danvics.hearth.StandIn
import com.danvics.hearth.core.FileEntry
import com.danvics.hearth.core.FileList
import com.danvics.hearth.core.OnDevice
import com.danvics.hearth.files.FilesModel
import com.danvics.hearth.files.Opening
import com.danvics.hearth.platform.CoreEvents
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

/** The recent files' shortcuts: which files have one, what a publish
 *  changes, and a shortcut's file opened by its path. */
class RecentShortcutsTest {
    @get:Rule val main = MainRule()
    @get:Rule val tmp = TemporaryFolder()

    private fun entry(path: String, dir: Boolean = false) = FileEntry(
        id = 1, path = path, parent = FilesModel.parentOf(path), name = path.substringAfterLast('/'), isDir = dir, size = 1,
        mtimeMs = 0, etag = "e", mime = "", favourite = false, shared = "", hasPreview = false, perms = 31, onDevice = OnDevice.NO,
    )

    @Test
    fun theFourNewestFilesHaveShortcuts() {
        val recent = listOf(entry("/a.txt"), entry("/Folder", dir = true), entry(""), entry("/Docs/b.pdf"), entry("/c.txt"), entry("/d.txt"), entry("/e.txt"))
        val items = RecentShortcuts.items(recent)
        assertEquals(listOf("/a.txt", "/Docs/b.pdf", "/c.txt", "/d.txt"), items.map { it.path })
        assertEquals(listOf("a.txt", "b.pdf", "c.txt", "d.txt"), items.map { it.label })
        assertEquals(listOf(0, 1, 2, 3), items.map { it.rank })
        assertEquals("file:/Docs/b.pdf", items[1].id)
        assertEquals(4, RecentShortcuts.MAX)
    }

    @Test
    fun aPublishPushesTheNewestAndRemovesTheRest() {
        val items = RecentShortcuts.items(listOf(entry("/new.txt"), entry("/a.txt")))
        val plan = RecentShortcuts.plan(published = listOf("file:/a.txt", "file:/old.txt", "file:/gone.txt"), items = items)
        assertEquals(items, plan.push)
        assertEquals(listOf("file:/old.txt", "file:/gone.txt"), plan.remove)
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
