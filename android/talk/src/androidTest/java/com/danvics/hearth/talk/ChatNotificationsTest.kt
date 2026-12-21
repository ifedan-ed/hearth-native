package com.danvics.hearth.talk

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.lifecycle.Lifecycle
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import com.danvics.hearth.talk.platform.ChatNotifications
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Talk's notifications of new messages, fed the payloads Hearth's FCM
 * sender writes (internal/push chat.go) as TalkPushService hands them on:
 * one notification per chat brought up to date, its tap opens the chat,
 * a chat on the screen gets none, a chat read elsewhere loses its own.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class ChatNotificationsTest {
    @get:Rule val compose = createEmptyComposeRule()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val ctx get() = instrumentation.targetContext
    private val device = UiDevice.getInstance(instrumentation)

    private fun push(json: String) = assertTrue(ChatNotifications.received(ctx, json))

    // Home can return before Android pauses Talk. Send once after the
    // pause, leaving the rest of the same five seconds for Android to post.
    private fun graceAfterHome(scenario: ActivityScenario<*>, send: () -> Unit) {
        assertEquals(Lifecycle.State.RESUMED, scenario.state)
        assertTrue("Android did not accept Home", device.pressHome())
        val paused = setOf(Lifecycle.State.STARTED, Lifecycle.State.CREATED)
        var sent = false
        compose.waitUntil(5_000) {
            if (!sent && scenario.state in paused) {
                assertNull("Talk still treats a chat as visible after pause", ChatNotifications.onScreen)
                send()
                sent = true
            }
            sent && ChatNotifications.shown(ctx) == setOf(4L)
        }
    }

    @Test
    fun oneNotificationPerChatOpensItAndGoesWhenRead() {
        // (Read to its end: the grant is done when the command is.)
        android.os.ParcelFileDescriptor.AutoCloseInputStream(
            instrumentation.uiAutomation.executeShellCommand("pm grant ${ctx.packageName} android.permission.POST_NOTIFICATIONS"),
        ).use { it.readBytes() }
        Shots.samples().use { scenario -> Shots.guard("chat-notifications") {
            compose.until("row:Grace Bello")
            // Two pushes of one chat: one notification, brought up to date.
            graceAfterHome(scenario) {
                push("""{"kind":"chat","room":"4","title":"Grace Bello","body":"New message"}""")
                push("""{"kind":"chat","room":"4","title":"Grace Bello","body":"2 new messages"}""")
            }
            device.openNotification()
            val n = device.wait(Until.findObject(By.text("2 new messages")), 10_000)
            assertNotNull("the chat's notification in the shade", n)
            Shots.shot("chat-notification")
            n.click()
            // The tap opens Grace's chat, and its notification goes.
            compose.waitUntilAtLeastOneExists(hasText("Grace Bello"), 15_000)
            compose.until("field")
            Shots.shot("chat-notification-opened")
            compose.waitUntil(5_000) { 4L !in ChatNotifications.shown(ctx) }
            // The chat on the screen gets none.
            assertTrue("Grace's chat must be in front", ChatNotifications.onScreen == 4L)
            push("""{"kind":"chat","room":"4","title":"Grace Bello","body":"New message"}""")
            Thread.sleep(1_000)
            assertTrue(4L !in ChatNotifications.shown(ctx))
            // Another chat's (one the list does not hold), read on another device: gone.
            push("""{"kind":"chat","room":"999","title":"Family","body":"New message from Mum"}""")
            compose.waitUntil(5_000) { 999L in ChatNotifications.shown(ctx) }
            push("""{"kind":"chat-read","room":"999"}""")
            compose.waitUntil(5_000) { 999L !in ChatNotifications.shown(ctx) }
            // The chat left open when the app goes behind: its new messages
            // are notified again (only a chat on the screen gets none).
            graceAfterHome(scenario) {
                push("""{"kind":"chat","room":"4","title":"Grace Bello","body":"New message"}""")
            }
            ChatNotifications.clear(ctx, 4)
            // A call push is no chat push.
            assertTrue(!ChatNotifications.received(ctx, """{"kind":"call","room":"7","call":"3","state":"end"}"""))
        } }
    }
}
