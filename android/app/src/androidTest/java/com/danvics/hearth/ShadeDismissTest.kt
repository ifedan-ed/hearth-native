package com.danvics.hearth

import android.app.NotificationManager
import android.content.Intent
import android.view.accessibility.AccessibilityNodeInfo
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
import org.junit.Assert.assertNotNull
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import java.util.concurrent.TimeUnit
import java.util.regex.Pattern

/**
 * What the person takes off the shade is read in Hearth, with no screen of
 * the app open: Hearth's pushes come as Firebase delivers them to a closed
 * app (its own notification keys), the app shows each, and one dismissed
 * in the shade, the rest with its Clear all, and one dismissed with
 * Hearth out of reach are all read there, none of them deleted. Needs an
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

    /**
     * One notification dismissed in the open shade by the row's own
     * Dismiss action, which is what a swipe ends in (and what TalkBack
     * offers): a swipe drawn by a test springs back on some emulators.
     */
    private fun dismiss(id: Long) {
        device.openNotification()
        checkNotNull(device.wait(Until.findObject(By.text("Notification $id")), 10_000)) { "notification $id is not in the open shade" }
        val automation = InstrumentationRegistry.getInstrumentation().uiAutomation
        waitFor("dismissed") {
            var row = automation.windows.firstNotNullOfOrNull { w -> w.root?.findAccessibilityNodeInfosByText("Notification $id")?.firstOrNull() }
            while (row != null && AccessibilityNodeInfo.AccessibilityAction.ACTION_DISMISS !in row.actionList) row = row.parent
            row?.performAction(AccessibilityNodeInfo.ACTION_DISMISS)
            Thread.sleep(500)
            id !in shade()
        }
    }

    @Test fun whatIsTakenOffTheShadeIsReadInHearth() {
        // One alone first: several are bundled and go together.
        push(2)
        waitFor("the push is shown") { shade() == setOf(2L) }
        // The app shows it, not Firebase: it can say it was dismissed.
        assertNotNull(manager.activeNotifications.single { it.tag == "n2" }.notification.deleteIntent)
        dismiss(2)
        waitFor("the dismissed one is read") { hearths().second == setOf(2L) }

        push(3)
        push(1)
        waitFor("the pushes are shown") { shade() == setOf(1L, 3L) }
        device.openNotification()
        val clear = device.wait(Until.findObject(By.text(Pattern.compile("clear all", Pattern.CASE_INSENSITIVE))), 10_000)
        assertNotNull("no Clear all in the shade", clear)
        Device.shot("shade-clear-all")
        clear.click()
        waitFor("the rest are read") { shade().isEmpty() && hearths().second == setOf(1L, 2L, 3L) }
        assertEquals("nothing is deleted", setOf(1L, 2L, 3L), hearths().first)

        // Hearth out of reach: it waits, and arrives once Hearth answers.
        Device.web("POST", "/standin/bell/web", """{"add":"Ada shared Plans with you"}""")
        push(4)
        waitFor("the new one is shown") { 4L in shade() }
        Device.network(false)
        dismiss(4)
        Thread.sleep(3_000)
        Device.network(true)
        waitFor("the one dismissed offline is read", seconds = 90) { 4L in hearths().second }
        assertEquals(setOf(1L, 2L, 3L, 4L), hearths().first)
    }
}
