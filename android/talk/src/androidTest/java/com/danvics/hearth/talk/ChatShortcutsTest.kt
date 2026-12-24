package com.danvics.hearth.talk

import android.content.Context
import android.content.Intent
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import com.danvics.hearth.signin.ServerChoice
import com.danvics.hearth.talk.app.TalkActivity
import com.danvics.hearth.talk.platform.ChatNotifications
import com.danvics.hearth.talk.platform.ChatShortcuts
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * A long press on Talk's icon: New chat always; signed in, the newest
 * chats by name; each intent (what a shortcut fires) opens its place, New
 * chat asked for while signed out after the sign-in; signing out removes
 * the chats, and takes the name off one on the home screen until its
 * account is back. The menu's shortcuts are read back from the system; the
 * launcher's own menu is not opened.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class ChatShortcutsTest {
    @get:Rule val compose = createEmptyComposeRule()

    private val ctx get() = InstrumentationRegistry.getInstrumentation().targetContext

    private fun chats() = ShortcutManagerCompat.getDynamicShortcuts(ctx).sortedBy { it.rank }

    private fun start(action: String, room: Long? = null): ActivityScenario<TalkActivity> {
        val intent = Intent(ctx, TalkActivity::class.java).setAction(action)
        if (room != null) intent.putExtra(ChatNotifications.EXTRA_ROOM, room)
        return ActivityScenario.launch(intent)
    }

    @Before fun clean() {
        Shots.signedOut()
        ChatShortcuts.clear(ctx)
        ServerChoice.choose(ctx, Shots.origin)
    }

    @After fun noServer() {
        ChatShortcuts.newChat.value = false
        Shots.signedOut()
        ctx.getSharedPreferences("server", Context.MODE_PRIVATE).edit().clear().commit()
    }

    @Test
    fun newChatAndTheNewestChatsAndNoneAfterSignOut() {
        HomeScreen.fresh("chat:")
        val fixed = ShortcutManagerCompat.getShortcuts(ctx, ShortcutManagerCompat.FLAG_MATCH_MANIFEST).map { it.id }
        assertEquals(listOf("new-chat"), fixed)
        var ben = 0L
        // Asked for while signed out: the sign-in, then New chat.
        start(ChatShortcuts.NEW_CHAT).use { Shots.guard("shortcut-new-chat") {
            compose.until("login")
            assertTrue(chats().isEmpty())
            signIn()
            compose.until("new-chat")
            Shots.shot("shortcut-new-chat")
            compose.waitUntil(20_000) { chats().isNotEmpty() }
            val shown = chats()
            assertTrue("${shown.map { it.id }}", shown.size <= ChatShortcuts.MAX)
            val chat = shown.first { it.shortLabel == "Ben Okafor" }
            ben = chat.intent.getLongExtra(ChatNotifications.EXTRA_ROOM, 0)
            assertTrue(ben > 0)
            // Dragged onto the home screen.
            HomeScreen.pin(chat.id)
        } }
        HomeScreen.icon("Ben Okafor") ?: throw AssertionError("the chat's name on the home screen: ${HomeScreen.seen()}")
        Shots.shot("pin-signed-in")
        // A chat's shortcut: the chat.
        start(ChatShortcuts.OPEN_CHAT, ben).use { scenario -> Shots.guard("shortcut-chat") {
            compose.until("chat")
            compose.waitUntilAtLeastOneExists(hasText("Ben Okafor"), 15_000)
            Shots.shot("shortcut-chat")
            Shots.keyboardDown(compose, scenario, "field")
            if (!Shots.wide) compose.onNodeWithTag("back").performClick()
            compose.until("nav:Settings")
            compose.onNodeWithTag("nav:Settings").performClick()
            compose.until("settings-sign-out")
            compose.onNodeWithTag("settings-sign-out").performScrollTo().performClick()
            compose.until("sign-out-confirm")
            compose.onNodeWithTag("sign-out-confirm").performClick()
            compose.until("login")
            compose.waitUntil(20_000) { chats().isEmpty() }
            compose.waitUntil(20_000) { pins() == listOf("Chat" to false) }
        } }
        // What the launcher shows, not only what Android holds.
        HomeScreen.icon("Chat") ?: throw AssertionError("the plain name: ${HomeScreen.seen()}")
        Shots.shot("pin-signed-out")
        assertNull("the chat's name after the sign-out", HomeScreen.icon("Ben Okafor"))
        // The same account back: the name, and a tap opens the chat.
        start(Intent.ACTION_MAIN).use { Shots.guard("pin-back") {
            signIn()
            compose.waitUntil(20_000) { pins() == listOf("Ben Okafor" to true) }
        } }
        val icon = HomeScreen.icon("Ben Okafor") ?: throw AssertionError("the chat's name with its account back: ${HomeScreen.seen()}")
        icon.click()
        val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
        assertTrue("the chat", device.wait(Until.hasObject(By.textContains("bring the map")), 20_000))
        Shots.shot("pin-opened")
    }

    /** The chats' shortcuts on the home screen: each one's name, and
     *  whether it works. */
    private fun pins() = HomeScreen.pins("chat:").map { it.shortLabel.toString() to it.isEnabled }

    private fun signIn() {
        compose.until("login")
        compose.onNodeWithTag("login").performTextInput("demo")
        compose.onNodeWithTag("password").performTextInput("demo")
        compose.onNodeWithTag("password").performImeAction()
    }
}
