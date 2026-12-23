package com.danvics.hearth

import android.app.NotificationManager
import android.content.Intent
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import com.danvics.hearth.push.Notifications
import com.google.android.gms.tasks.Tasks
import com.google.firebase.messaging.FcmBroadcastProcessor
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import java.util.concurrent.TimeUnit
import java.util.regex.Pattern

/**
 * What the person takes off the shade is read in Hearth, with no screen of
 * the app open: Hearth's pushes come as Firebase delivers them to a closed
 * app (its own notification keys), the app shows each, and those cleared
 * from the shade are read there, also with Hearth out of reach at first,
 * and none of them deleted. Needs an
 * emulator with internet: Android runs the sending only on a network it
 * has found to reach it (the test machine's emulator has none: GitHub's).
 */
@RunWith(AndroidJUnit4::class)
class ShadeDismissTest {
    private val context get() = InstrumentationRegistry.getInstrumentation().targetContext
    private val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private val manager get() = context.getSystemService(NotificationManager::class.java)

    @Before fun clean() {
        Device.resetStandin()
        Device.readShell("pm grant ${context.packageName} android.permission.POST_NOTIFICATIONS")
        Notifications.channel(context)
        manager.cancelAll()
        Device.signedInDemo()
    }

    @After fun back() {
        Device.network(true)
        Device.readShell("cmd statusbar collapse")
        manager.cancelAll()
    }

    /** Hearth's push of notification [id], as Google Play services hand it
     *  to the app: into Firebase's own receiver's processor, which queues
     *  it and starts the app's service (PushService). */
    private fun push(id: Long) {
        val message = Intent("com.google.android.c2dm.intent.RECEIVE")
            .putExtra("google.message_id", "m$id-${System.nanoTime()}").putExtra("from", "1")
            .putExtra("gcm.n.e", "1").putExtra("gcm.notification.title", "Hearth").putExtra("gcm.notification.body", "Notification $id")
            .putExtra("gcm.notification.tag", "n$id")
            .putExtra("id", "$id").putExtra("kind", "share").putExtra("link", "/files/all")
        Tasks.await(FcmBroadcastProcessor(context).process(message), 30, TimeUnit.SECONDS)
    }

    private fun shade(): Set<Long> = manager.activeNotifications.mapNotNull { Notifications.idOf(it.tag) }.toSet()

    /** Hearth's notifications: every id, and those read. */
    private fun hearths(): Pair<Set<Long>, Set<Long>> {
        val items = org.json.JSONObject(Device.web("GET", "/standin/bell").second).getJSONArray("items")
        val all = (0 until items.length()).map { items.getJSONObject(it) }
        return all.map { it.getLong("id") }.toSet() to all.filter { !it.isNull("readAt") }.map { it.getLong("id") }.toSet()
    }

    private fun waitFor(what: String, seconds: Int = 30, done: () -> Boolean) {
        val end = System.currentTimeMillis() + seconds * 1000
        while (!done()) {
            check(System.currentTimeMillis() < end) { "$what: the shade ${shade()}, Hearth ${hearths()}" }
            Thread.sleep(100)
        }
    }

    /** The open shade's Clear all, pressed until the shade has none (a
     *  press while it still opens is lost). A swipe drawn by a test springs
     *  back on some emulators, and both end in the same: Android sends each
     *  notification's delete intent. */
    private fun clearAll() {
        waitFor("cleared") {
            if (shade().isNotEmpty()) {
                device.openNotification()
                device.wait(Until.findObject(By.text(Pattern.compile("clear all", Pattern.CASE_INSENSITIVE))), 5_000)?.let {
                    Thread.sleep(1_000)
                    Device.shot("shade-clear-all")
                    runCatching { it.click() }
                }
                Thread.sleep(1_500)
            }
            shade().isEmpty()
        }
    }

    @Test fun whatIsTakenOffTheShadeIsReadInHearth() {
        push(3)
        push(1)
        waitFor("the pushes are shown") { shade() == setOf(1L, 3L) }
        // The app shows them, not Firebase: each can say it was dismissed.
        assertTrue(manager.activeNotifications.filter { Notifications.idOf(it.tag) != null }.all { it.notification.deleteIntent != null })
        clearAll()
        waitFor("the cleared ones are read") { hearths().second == setOf(1L, 3L) }

        // Hearth out of reach: it waits, and arrives once Hearth answers.
        push(2)
        waitFor("the new one is shown") { shade() == setOf(2L) }
        Device.network(false)
        clearAll()
        Thread.sleep(3_000)
        Device.network(true)
        waitFor("the one cleared offline is read", seconds = 90) { 2L in hearths().second }
        assertEquals("nothing is deleted", setOf(1L, 2L, 3L), hearths().first)
    }
}
