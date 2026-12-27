package com.danvics.hearth

import android.app.Notification
import android.app.NotificationManager
import androidx.lifecycle.Lifecycle
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import androidx.work.WorkInfo
import androidx.work.WorkManager
import com.danvics.hearth.core.TransferState
import com.danvics.hearth.transfers.Uploads
import kotlinx.coroutines.runBlocking
import org.junit.After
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

    /** The upload's notification: the file's name, its percentage and
     *  Cancel, which stops it and takes the notification away; one that is
     *  left alone goes when the file has arrived. */
    @Test
    fun anUploadsNotificationNamesItAndCancelsIt() {
        val core = Device.signedInDemo()
        Device.readShell("pm grant ${ctx.packageName} android.permission.POST_NOTIFICATIONS")
        val shown = ctx.getSystemService(NotificationManager::class.java)
        fun notice(name: String) = shown.activeNotifications.map { it.notification }
            .firstOrNull { it.extras.getCharSequence(Notification.EXTRA_TITLE).toString() == name }
        fun waitFor(what: String, done: () -> Boolean) {
            val end = System.currentTimeMillis() + 60_000
            while (!done()) {
                check(System.currentTimeMillis() < end) { "$what: ${shown.activeNotifications.map { it.notification.extras }}" }
                Thread.sleep(100)
            }
        }
        // In front, as when a person starts it: a service may start.
        Device.launch().use { scenario ->
            slow(4_000)
            val one = Uploads.stage(core, "Holiday.mp4").apply { writeBytes(ByteArray(60 shl 20)) }
            val id = Uploads.queueStaged(ctx, core, one, "/Documents", "Holiday.mp4")
            waitFor("the notification with its percentage") {
                notice("Holiday.mp4")?.extras?.getCharSequence(Notification.EXTRA_TEXT)?.matches(Regex("Uploading · [1-9]\\d?%")) == true
            }
            val n = notice("Holiday.mp4")!!
            assertTrue("Cancel", n.actions.map { it.title.toString() } == listOf("Cancel"))
            // The app left, as a person leaves it: it goes on.
            scenario.moveToState(Lifecycle.State.CREATED)
            UiDevice.getInstance(InstrumentationRegistry.getInstrumentation()).openNotification()
            Thread.sleep(1_500)
            Device.screencap("upload-notification")
            Device.readShell("cmd statusbar collapse")
            n.actions[0].actionIntent.send()
            waitFor("stopped") { core.transfers().single { it.id == id }.state == TransferState.CANCELLED }
            waitFor("the notification gone") { notice("Holiday.mp4") == null }
            slow(0)
            runBlocking { core.refreshFolder("/Documents") }
            assertTrue("nothing arrived", core.fileEntry("/Documents/Holiday.mp4") == null)
        }
        Device.launch().use {
            slow(2_000)
            val two = Uploads.stage(core, "Scan.pdf").apply { writeBytes(ByteArray(30 shl 20)) }
            Uploads.queueStaged(ctx, core, two, "/Documents", "Scan.pdf")
            waitFor("the second's notification") { notice("Scan.pdf") != null }
            awaitUploaded(core, "/Documents", "Scan.pdf", 30L shl 20)
            waitFor("gone once it has arrived") { notice("Scan.pdf") == null }
        }
    }

    /** Hearth answers each part of an upload [ms] later. */
    private fun slow(ms: Int) = check(Device.web("POST", "/standin/slow", """{"chunk_ms":$ms}""").first == 204) { "slow" }

    @After fun quick() = slow(0)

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
