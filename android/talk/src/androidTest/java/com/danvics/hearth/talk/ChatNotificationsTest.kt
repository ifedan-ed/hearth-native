package com.danvics.hearth.talk

import android.app.Notification
import android.app.NotificationManager
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import androidx.lifecycle.Lifecycle
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import com.danvics.hearth.talk.app.TalkApplication
import com.danvics.hearth.talk.platform.ChatNotifications
import com.danvics.hearth.talk.platform.TalkPushService
import com.google.firebase.messaging.RemoteMessage
import kotlinx.coroutines.runBlocking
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

    private fun grantNotifications() {
        // (Read to its end: the grant is done when the command is.)
        android.os.ParcelFileDescriptor.AutoCloseInputStream(
            instrumentation.uiAutomation.executeShellCommand("pm grant ${ctx.packageName} android.permission.POST_NOTIFICATIONS"),
        ).use { it.readBytes() }
    }

    @Test
    fun aPushAheadOfTheListSurvivesSearchAndReadingAnotherChat() {
        grantNotifications()
        try {
            Shots.samples().use { Shots.guard("chat-notification-ahead") {
                compose.until("row:Grace Bello")
                // Grace has one unread. Sam's push beat his room update,
                // so the cached list still shows him with zero unread.
                push("""{"kind":"chat","room":"5","title":"Sam Adeyemi","body":"New message"}""")
                push("""{"kind":"chat","room":"4","title":"Grace Bello","body":"New message"}""")
                compose.waitUntil(5_000) { ChatNotifications.shown(ctx) == setOf(4L, 5L) }
                compose.onNodeWithTag("search").performTextInput("Sam")
                compose.until("row:Sam Adeyemi")
                compose.onNodeWithTag("row:Grace Bello").assertDoesNotExist()
                compose.onNodeWithTag("search").performTextClearance()
                compose.until("row:Grace Bello")
                // Mark read without opening the chat. The list alone has
                // to dismiss Grace's notification and leave Sam's up.
                compose.onNodeWithTag("row:Grace Bello").performSemanticsAction(SemanticsActions.OnLongClick)
                compose.until("room-read")
                compose.onNodeWithTag("room-read").performClick()
                compose.waitUntil(5_000) { 4L !in ChatNotifications.shown(ctx) }
                assertEquals(setOf(5L), ChatNotifications.shown(ctx))
                push("""{"kind":"chat-read","room":"5"}""")
                compose.waitUntil(5_000) { ChatNotifications.shown(ctx).isEmpty() }
            } }
        } finally {
            ChatNotifications.clear(ctx, 4)
            ChatNotifications.clear(ctx, 5)
        }
    }

    /** Another account's message shows nothing (somebody whose session
     *  goes on on Hearth after a sign-out made offline); one's own does. */
    @Test
    fun anotherAccountsPushShowsNothing() {
        grantNotifications()
        val app = ctx.applicationContext as TalkApplication
        val service = TalkPushService()
        android.content.ContextWrapper::class.java.getDeclaredMethod("attachBaseContext", android.content.Context::class.java)
            .apply { isAccessible = true }.invoke(service, app)
        fun push(room: Int, account: Int) = service.onMessageReceived(RemoteMessage(android.os.Bundle().apply {
            putString("account", "$account")
            putString("kind", "chat")
            putString("room", "$room")
            putString("title", "Ada Okafor")
            putString("body", "New message")
        }))
        Shots.signedOut()
        runBlocking { app.services(Shots.origin).hearth.signIn("demo", "demo") }
        try {
            push(room = 5, account = 2)
            push(room = 4, account = 1)
            compose.waitUntil(10_000) { 4L in ChatNotifications.shown(ctx) }
            assertEquals(setOf(4L), ChatNotifications.shown(ctx))
        } finally {
            ChatNotifications.clear(ctx, 4)
            ChatNotifications.clear(ctx, 5)
            Shots.signedOut()
        }
    }

    @Test
    fun aRoomListCanOnlyDismissEarlierPosts() {
        grantNotifications()
        val manager = checkNotNull(ctx.getSystemService(NotificationManager::class.java))
        fun sam() = manager.activeNotifications.singleOrNull { it.tag == "talk-5" }
        try {
            Shots.samples().use { Shots.guard("chat-notification-replaced") {
                compose.until("row:Grace Bello")
                push("""{"kind":"chat","room":"4","title":"Grace Bello","body":"New message"}""")
                push("""{"kind":"chat","room":"5","title":"Sam Adeyemi","body":"New message"}""")
                compose.waitUntil(5_000) { ChatNotifications.shown(ctx) == setOf(4L, 5L) }
                push("""{"kind":"chat","room":"5","title":"Sam Adeyemi","body":"2 new messages"}""")
                compose.waitUntil(5_000) {
                    sam()?.notification?.extras?.getCharSequence(Notification.EXTRA_TEXT)?.toString() == "2 new messages"
                }
                val replaced = checkNotNull(sam()).postTime
                // A request from the very same millisecond cannot prove
                // the replacement was read. Let Android finish a different
                // cancellation before checking what stayed up.
                ChatNotifications.clearRead(ctx, setOf(5L), replaced)
                ChatNotifications.clearRead(ctx, setOf(4L), Long.MAX_VALUE)
                compose.waitUntil(5_000) { 4L !in ChatNotifications.shown(ctx) }
                assertEquals(setOf(5L), ChatNotifications.shown(ctx))
                ChatNotifications.clearRead(ctx, setOf(5L), replaced + 1)
                compose.waitUntil(5_000) { ChatNotifications.shown(ctx).isEmpty() }
            } }
        } finally {
            ChatNotifications.clear(ctx, 4)
            ChatNotifications.clear(ctx, 5)
        }
    }

    @Test
    fun oneNotificationPerChatOpensItAndGoesWhenRead() {
        grantNotifications()
        Shots.samples().use { scenario -> Shots.guard("chat-notifications") {
            compose.until("row:Grace Bello")
            val badge = hasText("1") and hasAnyAncestor(hasTestTag("row:Grace Bello"))
            compose.onNode(badge, useUnmergedTree = true).assertExists()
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
            // A tap alone can auto-cancel Android's notification. In a
            // split view the list stays visible and must record the read.
            val split = compose.onAllNodes(hasTestTag("chat-list")).fetchSemanticsNodes().isNotEmpty()
            compose.waitUntil(5_000) {
                4L !in ChatNotifications.shown(ctx) &&
                    (!split || compose.onAllNodes(badge, useUnmergedTree = true).fetchSemanticsNodes().isEmpty())
            }
            if (split) compose.onNodeWithTag("row:Grace Bello").assertExists()
            Shots.shot("chat-notification-opened")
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

    /** A Talk link opened in Hearth's app: Talk is started with its
     *  address, and opened on the list instead of that chat. */
    @Test
    fun aLinkFromHearthOpensItsChat() {
        val link = android.content.Intent(android.content.Intent.ACTION_MAIN).setData(android.net.Uri.parse("https://hearth.example/talk/r/4"))
        ChatNotifications.fromIntent(link)
        try {
            assertEquals(4L, ChatNotifications.opened.value)
            assertNull("read once", link.data)
        } finally {
            ChatNotifications.opened.value = null
        }
    }
}
