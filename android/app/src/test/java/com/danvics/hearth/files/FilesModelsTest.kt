package com.danvics.hearth.files

import com.danvics.hearth.MainRule
import com.danvics.hearth.StandIn
import com.danvics.hearth.core.FileList
import com.danvics.hearth.core.OnDevice
import com.danvics.hearth.core.Resolution
import com.danvics.hearth.core.ShareRole
import com.danvics.hearth.core.TransferState
import com.danvics.hearth.platform.CoreEvents
import com.danvics.hearth.testCore
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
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
import java.io.File

/** Files' models over the core, against the stand-in. */
class FilesModelsTest {
    @get:Rule val main = MainRule()
    @get:Rule val tmp = TemporaryFolder()

    private suspend fun until(ok: suspend () -> Boolean) = withTimeout(15_000) {
        while (!ok()) delay(50)
    }

    private suspend fun <T> onMain(block: () -> T): T = withContext(Dispatchers.Main) { block() }

    @Test
    fun placesSearchAndActions() = runBlocking {
        StandIn().use { s ->
            val events = CoreEvents()
            val core = testCore(s.origin, tmp.root, events)
            core.signIn("demo", "demo")
            val m = onMain { FilesModel(core, events) }
            onMain { m.refresh("/") }
            until { onMain { m.rows("/").count } == 7 }

            // Places.
            onMain { m.show(Place.Favourites) }
            until { onMain { m.listRows(FileList.FAVOURITES).count } > 0 }
            onMain { m.show(Place.SharedWithMe) }
            until { onMain { m.listRows(FileList.SHARED_WITH_ME).count } == 2 }
            val trip = onMain { m.listRows(FileList.SHARED_WITH_ME).row(0)!! }
            assertEquals("Ada Lovelace", trip.owner)
            assertEquals("edit", trip.role)
            onMain { m.addToMyFiles(trip.shareId) }
            until { core.fileEntry("/Trip plans") != null }

            // A folder found in a list opens in one's folders.
            onMain { m.open(core.fileEntry("/Trip plans")!!) }
            assertEquals(Place.MyFiles, onMain { m.place })
            assertEquals("/Trip plans", onMain { m.current })
            onMain { m.back(false) }

            // Search: the device at once, then Hearth.
            onMain { m.search("welc") }
            assertEquals(listOf("Welcome.txt"), onMain { m.foundHere.map { it.name } })
            until { onMain { m.listRows(FileList.SEARCH).count } == 1 }
            onMain { m.search(null) }
            assertTrue(onMain { m.foundHere.isEmpty() })

            // Opening: a PDF goes to the PDF screen, a sheet to Hearth
            // Office, a text file is fetched for the app's text viewer.
            val pdf = core.fileEntry("/Reading list.pdf")!!
            val text = core.fileEntry("/Welcome.txt")!!
            val opened = mutableListOf<Opening>()
            val job = kotlinx.coroutines.CoroutineScope(Dispatchers.Main).launch { m.openings.collect { opened += it } }
            onMain { m.openFile(pdf) }
            onMain { m.openFile(core.fileEntry("/Budget 2026.xlsx")!!) }
            onMain { m.openFile(text) }
            until { opened.size == 3 }
            job.cancel()
            assertEquals(Opening.Pdf(pdf), opened[0])
            val sheet = core.fileEntry("/Budget 2026.xlsx")!!
            assertEquals(Opening.Web("/office/${sheet.id}", sheet.name), opened[1])
            assertTrue(File((opened[2] as Opening.Text).local).exists())

            // Actions.
            val welcome = core.fileEntry("/Welcome.txt")!!
            onMain { m.rename(welcome, "Hello.txt") }
            until { core.fileEntry("/Hello.txt") != null }
            onMain { m.favourite(core.fileEntry("/Hello.txt")!!, true) }
            until { core.fileEntry("/Hello.txt")!!.favourite }
            onMain { m.newFolder("Box") }
            until { core.fileEntry("/Box") != null }
            onMain { m.moveInto(core.fileEntry("/Hello.txt")!!, "/Box") }
            until { core.fileEntry("/Hello.txt") == null }
            onMain { m.delete(core.fileEntry("/Box")!!) }
            until { core.fileEntry("/Box") == null }

            // A copy made on Hearth, beside its original under Hearth's
            // name for it; deleted, it is in the Trash, comes back where
            // it was, and deleted again is deleted for good.
            val copy = "Budget 2026 copy.xlsx"
            onMain { m.copyInto(core.fileEntry("/Budget 2026.xlsx")!!, "/") }
            until { core.fileEntry("/$copy") != null }
            onMain { m.delete(core.fileEntry("/$copy")!!) }
            until { core.fileEntry("/$copy") == null }
            onMain { m.show(Place.Trash) }
            until { onMain { m.trash }?.any { it.name == copy } == true }
            assertEquals("/$copy", onMain { m.trash!!.first { it.name == copy }.originalPath })
            onMain { m.restore(m.trash!!.first { it.name == copy }) }
            until { core.fileEntry("/$copy") != null && onMain { m.trash }?.none { it.name == copy } == true }
            onMain { m.delete(core.fileEntry("/$copy")!!) }
            until { core.fileEntry("/$copy") == null }
            onMain { m.show(Place.Trash) }
            until { onMain { m.trash }?.any { it.name == copy } == true }
            onMain { m.deleteForever(m.trash!!.first { it.name == copy }) }
            until { onMain { m.trash }?.none { it.name == copy } == true }
            onMain { m.emptyTrash() }
            until { onMain { m.trash }?.isEmpty() == true }
            onMain { m.show(Place.MyFiles) }

            // Keep offline, and the Offline place lists it.
            val budget = core.fileEntry("/Budget 2026.xlsx")!!
            onMain { m.keep(budget, true) }
            core.runTransfers(30_000u, null)
            assertEquals(OnDevice.KEPT, core.fileEntry("/Budget 2026.xlsx")!!.onDevice)
            onMain { m.show(Place.Offline) }
            assertEquals(listOf("Budget 2026.xlsx"), onMain { m.kept.map { it.name } })

        }
    }

    @Test
    fun transfersAndSharing() = runBlocking {
        StandIn().use { s ->
            val events = CoreEvents()
            val core = testCore(s.origin, tmp.root, events)
            core.signIn("demo", "demo")
            core.refreshFolder("/")
            val t = onMain { TransfersModel(core, events) }
            // A taken name: a conflict, settled by keeping both.
            val f = File(core.stagingDir(), "w").apply { writeText("x") }
            core.upload(f.path, true, "/", "Welcome.txt", false)
            core.runTransfers(30_000u, null)
            until { onMain { t.transfers.any { it.state == TransferState.CONFLICT } } }
            onMain { t.resolve(t.transfers.first { it.state == TransferState.CONFLICT }, Resolution.KEEP_BOTH) }
            core.runTransfers(30_000u, null)
            until { onMain { t.transfers.all { it.state == TransferState.DONE } } }
            core.refreshFolder("/")
            val n = core.folderCount("/").toInt()
            assertTrue(core.folderPage("/", FolderRows.BY_NAME, 0u, n.toULong()).any { it.name == "Welcome (2).txt" })

            // Sharing: roles offered, a link, a person, a role change, the end.
            val e = core.fileEntry("/Documents")!!
            val sh = onMain { SharingModel(core, e) }
            until { onMain { sh.shares } != null }
            assertEquals(listOf(ShareRole.VIEW, ShareRole.EDIT, ShareRole.UPLOAD), onMain { sh.roles(link = true) })
            onMain { sh.link(ShareRole.UPLOAD) }
            until { onMain { sh.links.size } == 1 }
            assertEquals(ShareRole.UPLOAD, onMain { sh.links[0].role })
            onMain { sh.find("grace") }
            until { onMain { sh.found.size } == 1 }
            onMain { sh.shareWith(sh.found[0], ShareRole.EDIT) }
            until { onMain { sh.people.size } == 1 }
            assertEquals(15L, onMain { sh.people[0].perms })
            onMain { sh.setRole(sh.people[0], ShareRole.VIEW) }
            until { onMain { sh.people[0].role } == ShareRole.VIEW }
            onMain { sh.unshare(sh.people[0]) }
            until { onMain { sh.people.isEmpty() } }
            assertNull(onMain { sh.problem })
        }
    }
}
