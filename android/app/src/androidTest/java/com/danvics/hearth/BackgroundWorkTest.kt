package com.danvics.hearth

import android.app.Notification
import android.app.NotificationManager
import android.app.job.JobInfo
import android.app.job.JobScheduler
import android.os.Build
import androidx.annotation.RequiresApi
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
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The background transfers carrying on after the screens are gone: from
 * Android 14 in a job of the person's own (TransferJobService), or, when
 * Android refuses it, in WorkManager's; before it in WorkManager's alone.
 * (The rule that such a job is only taken with the app on screen does not
 * hold for an app under test: the lane's transfers_check has it.)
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
        awaitUploaded(core, "/Documents", "Background.bin", 3L shl 20)
    }

    /** Android refusing the person's job (here its permission is taken
     *  away, as Settings can): WorkManager sends the upload, as a job
     *  without a foreground service. */
    @Test
    fun refusedAsAJobItGoesAsOrdinaryWork() {
        assumeTrue(Build.VERSION.SDK_INT >= 34)
        val core = Device.signedInDemo()
        waitFor("no job left") { job() == null }
        Device.readShell("cmd appops set ${ctx.packageName} RUN_USER_INITIATED_JOBS ignore")
        try {
            slow(1_000)
            val f = Uploads.stage(core, "Refused.bin").apply { writeBytes(ByteArray(30 shl 20)) }
            Uploads.queueStaged(ctx, core, f, "/Documents", "Refused.bin")
            val wm = WorkManager.getInstance(ctx)
            waitFor("WorkManager's run") { wm.getWorkInfosForUniqueWork("transfers").get().any { it.state == WorkInfo.State.RUNNING } }
            assertNull("no job of the person's", job())
            awaitUploaded(core, "/Documents", "Refused.bin", 30L shl 20)
            assertNull("no foreground service, so no notification", notice("Refused.bin"))
        } finally {
            Device.readShell("cmd appops set ${ctx.packageName} RUN_USER_INITIATED_JOBS default")
        }
    }

    /** Android ending the job in the middle of an upload (as it does with
     *  its time up): the job comes back and sends the rest. */
    @Test
    fun aJobAndroidStopsComesBackAndFinishes() {
        assumeTrue(Build.VERSION.SDK_INT >= 34)
        val core = Device.signedInDemo()
        Device.launch().use {
            slow(3_000)
            val f = Uploads.stage(core, "Stopped.bin").apply { writeBytes(ByteArray(80 shl 20)) }
            val id = Uploads.queueStaged(ctx, core, f, "/Documents", "Stopped.bin")
            waitFor("its first part sent") { core.transfers().single { it.id == id }.done > 0 }
            assertTrue("a job the person started", job()!!.isUserInitiated)
            Device.readShell("cmd jobscheduler timeout -n transfers ${ctx.packageName} 1")
            waitFor("stopped: its notification gone") { notice("Stopped.bin") == null }
            assertEquals(TransferState.QUEUED, core.transfers().single { it.id == id }.state)
            waitFor("kept to run again") { job() != null }
            slow(0)
            // Without the wait Android puts before it.
            Device.readShell("cmd jobscheduler run -f -n transfers ${ctx.packageName} 1")
            awaitUploaded(core, "/Documents", "Stopped.bin", 80L shl 20)
            waitFor("done with") { job() == null }
        }
    }

    /** The upload's notification: the file's name, its percentage and
     *  Cancel, which stops it and takes the notification away; one that is
     *  left alone goes when the file has arrived. */
    @Test
    fun anUploadsNotificationNamesItAndCancelsIt() {
        val core = Device.signedInDemo()
        Device.readShell("pm grant ${ctx.packageName} android.permission.POST_NOTIFICATIONS")
        // In front, as when a person starts it.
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
            val services = Device.readShell("dumpsys activity services ${ctx.packageName}")
            assertEquals("WorkManager's service, before Android 14 alone", Build.VERSION.SDK_INT < 34, "SystemForegroundService" in services)
            assertEquals("the person's job, from Android 14 on", Build.VERSION.SDK_INT >= 34, "TransferJobService" in services)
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
        Device.launch().use { scenario ->
            slow(2_000)
            val two = Uploads.stage(core, "Scan.pdf").apply { writeBytes(ByteArray(30 shl 20)) }
            Uploads.queueStaged(ctx, core, two, "/Documents", "Scan.pdf")
            waitFor("the second's notification") { notice("Scan.pdf") != null }
            scenario.moveToState(Lifecycle.State.CREATED)
            awaitUploaded(core, "/Documents", "Scan.pdf", 30L shl 20)
            waitFor("gone once it has arrived") { notice("Scan.pdf") == null }
        }
    }

    private val shown = ctx.getSystemService(NotificationManager::class.java)

    /** The notification titled [name], if it is in the shade. */
    private fun notice(name: String): Notification? = shown.activeNotifications.map { it.notification }
        .firstOrNull { it.extras.getCharSequence(Notification.EXTRA_TITLE).toString() == name }

    private fun waitFor(what: String, done: () -> Boolean) {
        val end = System.currentTimeMillis() + 60_000
        while (!done()) {
            check(System.currentTimeMillis() < end) { "$what: ${shown.activeNotifications.map { it.notification.extras }}" }
            Thread.sleep(100)
        }
    }

    /** The person's transfer job, waiting or under way (Android 14 on). */
    @RequiresApi(34)
    private fun job(): JobInfo? = ctx.getSystemService(JobScheduler::class.java).forNamespace("transfers").getPendingJob(1)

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
