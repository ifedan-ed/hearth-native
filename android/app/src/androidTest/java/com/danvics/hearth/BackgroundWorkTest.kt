package com.danvics.hearth

import androidx.lifecycle.Lifecycle
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.work.WorkInfo
import androidx.work.WorkManager
import com.danvics.hearth.transfers.Uploads
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The background transfers carrying on after the screens are gone. (No
 * share target: documents reach Hearth through the DocumentsProvider
 * only, Maintainer 2026-12-02.)
 */
@RunWith(AndroidJUnit4::class)
class BackgroundWorkTest {
    private val ctx = InstrumentationRegistry.getInstrumentation().targetContext

    @Before fun clean() = Device.resetStandin()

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
