package com.danvics.hearth

import android.provider.DocumentsContract
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.Flows.openRow
import com.danvics.hearth.Flows.files
import com.danvics.hearth.Flows.row
import com.danvics.hearth.Flows.until
import com.danvics.hearth.core.OnDevice
import com.danvics.hearth.core.ShareRole
import com.danvics.hearth.provider.HearthDocumentsProvider
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

/**
 * Not part of the suite: Files against live Hearth with the lane's
 * temporary account (as LiveFlow, read from /data/local/tmp/hearth-live).
 * Sample files only, made by the test and removed by it: browse, an
 * upload, a download, keep offline, rename, move, a share link (removed),
 * a read through the documents provider, delete.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class LiveFiles {
    @get:Rule val compose = createEmptyComposeRule()

    @Before fun clean() = Device.signedOut()

    @Test
    fun filesOnLiveHearth() {
        val (user, password) = Device.readShell("cat /data/local/tmp/hearth-live").lines()
        val ctx = InstrumentationRegistry.getInstrumentation().targetContext
        Device.launch().use {
            compose.until("login")
            compose.onNodeWithTag("login").performScrollTo().performTextInput(user)
            compose.onNodeWithTag("password").performScrollTo().performTextInput(password)
            compose.onNodeWithTag("password").performImeAction()
            compose.files()
            compose.row("Documents")
            val core = Device.services().hearth
            runBlocking {
                // Upload a sample, then fetch it back.
                val sample = File(core.stagingDir(), "sample").apply { writeText("Hearth native sample ${System.currentTimeMillis()}") }
                val text = sample.readText()
                val id = core.upload(sample.path, true, "/", "Native sample.txt", false)
                assertEquals(1u, core.runTransfers(60_000u, listOf(id)).finished)
                core.refreshFolder("/")
                compose.row("Native sample.txt")
                Device.shot("live-files-uploaded")
                val opened = core.openFile("/Native sample.txt")
                assertEquals(text, File(opened.local).readText())

                // Keep offline.
                core.keepOffline("/Native sample.txt", true)
                core.runTransfers(60_000u, null)
                assertEquals(OnDevice.KEPT, core.fileEntry("/Native sample.txt")!!.onDevice)

                // A link, then none.
                val link = core.shareLink("/Native sample.txt", ShareRole.VIEW, null)
                assertTrue(link.url.startsWith("https://"))
                core.unshare(link)

                // Through the documents provider, as the system's picker reads.
                val uri = DocumentsContract.buildDocumentUri(HearthDocumentsProvider.authority(ctx), "/Native sample.txt")
                assertEquals(text, ctx.contentResolver.openInputStream(uri)!!.use { it.readBytes().decodeToString() })

                // Rename, move, delete.
                core.rename("/Native sample.txt", "Native sample 2.txt")
                core.moveInto("/Native sample 2.txt", "/Documents")
                core.refreshFolder("/Documents")
                assertTrue(core.fileEntry("/Documents/Native sample 2.txt") != null)
                compose.openRow("Documents")
                compose.row("Native sample 2.txt")
                Device.shot("live-files-moved")
                core.delete("/Documents/Native sample 2.txt")
                core.refreshFolder("/Documents")
                assertEquals(null, core.fileEntry("/Documents/Native sample 2.txt"))
            }
            compose.waitUntilDoesNotExist(hasTestTag("row:Native sample 2.txt"), Flows.WAIT)
            Device.screencap("live-files")
        }
    }
}
