package com.danvics.hearth

import android.app.NotificationManager
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeLeft
import androidx.compose.ui.test.swipeRight
import androidx.compose.ui.unit.dp
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.Flows.WAIT
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.until
import com.danvics.hearth.push.Notifications
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The bell follows Hearth, and what is done in it reaches Hearth: a
 * notification deleted on the web leaves the open list by itself and
 * comes off the shade, one read there loses its mark, a new one arrives;
 * a swipe deletes one, Clear all the rest, on Hearth too; one deleted
 * while Hearth cannot be reached stays deleted and is deleted on Hearth
 * once it answers; and the app started again shows Hearth's list.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class BellFlowTest {
    @get:Rule val compose = createEmptyComposeRule()

    private val context get() = InstrumentationRegistry.getInstrumentation().targetContext

    @Before fun clean() {
        Device.signedOut()
        Device.resetStandin()
        // The shade's part needs the app's notifications allowed and its
        // channel (made at start only by a build with push).
        Device.readShell("pm grant ${context.packageName} android.permission.POST_NOTIFICATIONS")
        Notifications.channel(context)
    }

    @After fun online() {
        Device.network(true)
        context.getSystemService(NotificationManager::class.java).cancelAll()
    }

    /** The ids of the notifications Hearth has, newest first ("[3,1]"). */
    private fun hearths(): String =
        Regex("\"id\":(\\d+)").findAll(Device.web("GET", "/standin/bell").second).joinToString(",", "[", "]") { it.groupValues[1] }

    /** Hearth's notifications on the shade, by Hearth's id. */
    private fun shade(): Set<Long> =
        context.getSystemService(NotificationManager::class.java).activeNotifications.mapNotNull { Notifications.idOf(it.tag) }.toSet()

    /** Waits until [done]; [what] says what was wrong when it never was. */
    private fun waitFor(what: () -> String, seconds: Int = 20, done: () -> Boolean) {
        val end = System.currentTimeMillis() + seconds * 1000
        while (!done()) {
            check(System.currentTimeMillis() < end) { what() }
            Thread.sleep(100)
        }
    }

    @Test
    fun theBellFollowsHearthAndChangesReachIt() {
        Device.launch().use {
            compose.password("demo", "demo")
            compose.until("home")
            // Hearth's push of each of the three, as the phone shows them.
            for (id in listOf(3L, 2L, 1L)) Notifications.show(context, id, 0, "Hearth", "Notification $id", "/files/all")
            waitFor({ "the three are not on the shade" }) { shade() == setOf(3L, 2L, 1L) }
            compose.onNodeWithTag("bell").performClick()
            compose.waitUntilExactlyOneExists(hasTestTag("bell-unread:3"), WAIT)
            Device.shot("bell-1-three")

            // On the web: 2 deleted, 1 read. The open list follows by
            // itself, and both come off the shade; 3, unread, stays.
            Device.web("POST", "/standin/bell/web", """{"delete":2}""")
            compose.waitUntilDoesNotExist(hasTestTag("bell-item:2"), 5_000)
            Device.web("POST", "/standin/bell/web", """{"read":1}""")
            compose.waitUntilExactlyOneExists(hasTestTag("bell-read:1"), 5_000)
            waitFor({ "what was deleted and read on the web is still on the shade: ${shade()}" }) { shade() == setOf(3L) }
            Device.shot("bell-2-web-deleted-one-read-one")

            // Swiped towards the end: read, and it stays. Towards the
            // start: deleted, here and on Hearth, and off the shade.
            // Each direction held part of the way first, as a finger
            // shows what the swipe will do, then let go to spring back.
            fun held(dx: Float, name: String) {
                // Short of the row's threshold, and still before the
                // finger lifts, so neither the distance nor a fling acts.
                compose.onNodeWithTag("bell-item:3").performTouchInput {
                    down(center)
                    repeat(4) { moveBy(Offset(dx * 10.dp.toPx(), 0f), delayMillis = 40) }
                    repeat(6) { moveBy(Offset.Zero, delayMillis = 50) }
                }
                compose.waitForIdle()
                Device.shot(name)
                compose.onNodeWithTag("bell-item:3").performTouchInput {
                    repeat(6) { moveBy(Offset.Zero, delayMillis = 50) }
                    up()
                }
                compose.waitForIdle()
            }
            held(1f, "bell-2-swipe-read")
            compose.onNodeWithTag("bell-item:3").performTouchInput { swipeRight() }
            compose.waitUntilExactlyOneExists(hasTestTag("bell-read:3"), WAIT)
            held(-1f, "bell-2-swipe-delete")
            compose.onNodeWithTag("bell-item:3").performTouchInput { swipeLeft() }
            compose.waitUntilDoesNotExist(hasTestTag("bell-item:3"), 5_000)
            waitFor({ "Hearth still has the deleted one: ${hearths()}" }) { hearths() == "[1]" }
            waitFor({ "the deleted one is still on the shade" }) { shade().isEmpty() }
            Device.shot("bell-3-deleted-here")

            // New ones arrive while the list is open.
            Device.web("POST", "/standin/bell/web", """{"add":"Ada shared Plans with you"}""")
            compose.waitUntilExactlyOneExists(hasTestTag("bell-unread:4"), 5_000)
            Device.web("POST", "/standin/bell/web", """{"add":"Ada shared Minutes with you"}""")
            compose.waitUntilExactlyOneExists(hasTestTag("bell-unread:5"), 5_000)
            Device.shot("bell-4-new-ones")

            // Hearth unreachable: a delete shows at once and waits; back,
            // it reaches Hearth and nothing comes back.
            Device.network(false)
            compose.onNodeWithTag("bell-item:5").performTouchInput { swipeLeft() }
            compose.waitUntilDoesNotExist(hasTestTag("bell-item:5"), 5_000)
            assertEquals("[5,4,1]", hearths())
            Device.shot("bell-5-deleted-offline")
            Device.network(true)
            waitFor({ "the offline delete never reached Hearth: ${hearths()}" }, seconds = 90) { hearths() == "[4,1]" }
            compose.waitUntilDoesNotExist(hasTestTag("bell-item:5"), 5_000)

            // Clear all, after its one question: none here, none on Hearth.
            compose.onNodeWithTag("bell-more").performClick()
            compose.onNodeWithTag("bell-clear-all").performClick()
            compose.onNodeWithTag("bell-clear-ok").performClick()
            compose.waitUntilExactlyOneExists(hasTestTag("bell-empty"), 5_000)
            waitFor({ "Hearth still has some: ${hearths()}" }) { hearths() == "[]" }
            Device.shot("bell-6-cleared")
        }
        // The app closed; meanwhile two arrive and one of them is deleted
        // on the web. Started again, the bell is Hearth's: the one left.
        Device.web("POST", "/standin/bell/web", """{"add":"Ben shared Notes with you"}""")
        Device.web("POST", "/standin/bell/web", """{"add":"Ben shared Photos with you"}""")
        Device.web("POST", "/standin/bell/web", """{"delete":6}""")
        Device.launch().use {
            compose.until("home")
            compose.onNodeWithTag("bell").performClick()
            compose.waitUntilExactlyOneExists(hasTestTag("bell-unread:7"), WAIT)
            compose.waitUntilDoesNotExist(hasTestTag("bell-item:6"), 5_000)
            Device.shot("bell-7-next-open")
        }
    }
}
