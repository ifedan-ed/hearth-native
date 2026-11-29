package com.danvics.hearth

import android.content.Intent
import android.net.Uri
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.lifecycle.Lifecycle
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.work.WorkInfo
import androidx.work.WorkManager
import com.danvics.hearth.Flows.until
import com.danvics.hearth.share.ShareActivity
import com.danvics.hearth.transfers.Uploads
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

/**
 * Send to Hearth from another app (the share sheet's intent), and the
 * background transfers carrying on after the screens are gone.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class ShareAndWorkTest {
    @get:Rule val compose = createEmptyComposeRule()
    private val ctx = InstrumentationRegistry.getInstrumentation().targetContext

    @Before fun clean() = Device.resetStandin()

    @Test
    fun sharedFromAnotherAppIsUploaded() {
        val core = Device.signedInDemo()
        val file = File(ctx.cacheDir, "Shared photo.jpg").apply { writeBytes(ByteArray(50_000) { (it % 251).toByte() }) }
        val intent = Intent(ctx, ShareActivity::class.java).setAction(Intent.ACTION_SEND).setType("image/jpeg")
            .putExtra(Intent.EXTRA_STREAM, Uri.fromFile(file))
        ActivityScenario.launch<ShareActivity>(intent).use { s ->
            compose.until("folder-picker")
            Device.shot("share-target")
            compose.until("pick:Photos")
            compose.onNodeWithTag("pick:Photos").performClick()
            compose.waitUntil(Flows.WAIT) { compose.onAllNodes(androidx.compose.ui.test.hasTestTag("pick:Photos")).fetchSemanticsNodes().isEmpty() }
            compose.onNodeWithTag("picker-ok").performClick()
            val until = System.currentTimeMillis() + 30_000
            while (s.state != Lifecycle.State.DESTROYED && System.currentTimeMillis() < until) Thread.sleep(200)
            if (s.state != Lifecycle.State.DESTROYED) Device.shot("failed-share-target")
            assertEquals(Lifecycle.State.DESTROYED, s.state)
        }
        awaitUploaded(core, "/Photos", "Shared photo.jpg", 50_000)
    }

    @Test
    fun transfersGoOnAfterTheActivityIsGone() {
        val core = Device.signedInDemo()
        Device.launch().use { it.moveToState(Lifecycle.State.DESTROYED) }
        val f = Uploads.stage(core, "Background.bin").apply { writeBytes(ByteArray(3 shl 20) { (it % 253).toByte() }) }
        Uploads.queueStaged(ctx, core, f, "/Documents", "Background.bin")
        // WorkManager runs it with no screen of the app open.
        val wm = WorkManager.getInstance(ctx)
        val until = System.currentTimeMillis() + 60_000
        while (System.currentTimeMillis() < until) {
            val infos = wm.getWorkInfosForUniqueWork("transfers").get()
            if (infos.isNotEmpty() && infos.all { it.state.isFinished }) break
            Thread.sleep(300)
        }
        assertTrue(wm.getWorkInfosForUniqueWork("transfers").get().any { it.state == WorkInfo.State.SUCCEEDED })
        awaitUploaded(core, "/Documents", "Background.bin", 3L shl 20)
    }

    private fun awaitUploaded(core: com.danvics.hearth.core.HearthInterface, dir: String, name: String, size: Long) = runBlocking {
        val until = System.currentTimeMillis() + 60_000
        while (System.currentTimeMillis() < until) {
            core.refreshFolder(dir)
            if (core.fileEntry("$dir/$name")?.size == size) return@runBlocking
            Thread.sleep(500)
        }
        error("$name never reached $dir")
    }
}
