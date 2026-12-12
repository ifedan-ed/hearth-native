package com.danvics.hearth.talk

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasAnyDescendant
import androidx.compose.ui.test.hasStateDescription
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.swipeLeft
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Hearth Talk's screens over the sample chats (the mockups' data), with a
 * screenshot of each: the list, a row swiped, the chat with Ada, a sent
 * message, a message's actions, the attach sheet, a
 * photo full screen, the video call, Calls and Settings.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class TalkFlowTest {
    @get:Rule val compose = createEmptyComposeRule()

    /**
     * A group call the host split into breakout rooms on the web: the app
     * moves into the room Hearth places it in (Room 2 and its time left),
     * shows the host's broadcast and the room's whiteboard as the web drew
     * it (a box, a stroke, a word), and hides the board on its button. The
     * sample call hands over the web's packets.
     */
    @Test
    fun breakoutAndBoard() {
        Shots.samples(breakout = 2).use { Shots.guard("breakoutAndBoard") {
            compose.until("row:Family")
            compose.onNodeWithTag("row:Family").performClick()
            compose.until("voice-call")
            compose.onNodeWithTag("voice-call").performClick()
            compose.until("call")
            compose.until("call-room")
            compose.onNode(hasTestTag("call-room") and hasText("Room 2", substring = true)).assertExists()
            compose.until("call-board")
            compose.onNode(hasTestTag("call-board") and hasStateDescription("3 shapes")).assertExists()
            compose.waitUntilAtLeastOneExists(hasTestTag("call-said") and hasAnyDescendant(hasText("Five minutes left")), 10_000)
            Shots.shot("call-breakout-board")
            compose.onNodeWithTag("call-board-toggle").performClick()
            compose.waitUntilDoesNotExist(hasTestTag("call-board"), 5_000)
            compose.onNodeWithTag("call-end").performClick()
            compose.waitUntilDoesNotExist(hasTestTag("call"), 5_000)
        } }
    }

    @Test
    fun everyScreen() {
        Shots.samples().use { Shots.guard("everyScreen") {
            compose.until("row:Grace Bello")
            Shots.shot("list")

            // A row swiped towards the start: Pin and Mute.
            compose.onNodeWithTag("row:Grace Bello").performTouchInput { swipeLeft() }
            compose.until("swipe-mute:Grace Bello")
            Shots.shot("list-swiped")
            compose.onNodeWithTag("swipe-mute:Grace Bello").performClick()
            // Back as the mockups have it (the list shows in the tablet's other shots).
            compose.onNodeWithTag("row:Grace Bello").performTouchInput { swipeLeft() }
            compose.until("swipe-mute:Grace Bello")
            compose.onNodeWithTag("swipe-mute:Grace Bello").performClick()

            // The chat with Ada (pinned).
            compose.onNodeWithTag("row:Ada Okafor").performClick()
            compose.until("chat")
            compose.until("presence")
            // The chat's own column settled (on a phone the list has gone).
            compose.until("messages")
            if (!Shots.wide) compose.waitUntilDoesNotExist(hasTestTag("chat-list"), 5_000)
            Shots.shot("chat")

            // Sending: the message is in the column at once.
            compose.onNodeWithTag("field").performTextInput("On my way")
            compose.until("send")
            Shots.shot("chat-typing")
            Shots.send(compose)
            compose.waitUntilAtLeastOneExists(hasText("On my way"), 5_000)

            // A long press: reactions, Reply, Copy, Forward, Delete.
            compose.onNode(hasText("On my way") and hasAnyAncestor(hasTestTag("messages"))).performTouchInput { longClick() }
            compose.until("actions")
            Shots.shot("chat-actions")
            compose.onNodeWithTag("react:👍").performClick()
            compose.waitUntilAtLeastOneExists(hasTestTag("reaction:local-1:👍"), 5_000)

            // A photo full screen; a tap closes it.
            // The keyboard from sending moves the message list as it goes
            // down (the test machine's and GitHub's dark look, 2026-12-03; EAS's
            // light look, 2026-12-04; a photo scrolled to and then slid
            // away, GitHub 2026-12-10): it is put away and waited on until
            // down and the list still, then the list is scrolled to the
            // photo, which is waited on until still, and tapped once.
            Shots.keyboardDown(compose, it, "messages")
            compose.onNodeWithTag("messages").performScrollToNode(hasTestTag("picture:ada-103"))
            compose.untilStill("picture:ada-103")
            // At the largest text the photo can sit partly under the chat's
            // header (whose photo and name open the details): tapped in the
            // middle of its part below the header.
            val header = compose.onNodeWithTag("header-details").fetchSemanticsNode().boundsInRoot
            val photo = compose.onNodeWithTag("picture:ada-103").fetchSemanticsNode().boundsInRoot
            val top = maxOf(photo.top, header.bottom)
            compose.onNodeWithTag("picture:ada-103").performTouchInput {
                click(Offset(width / 2f, (top + photo.bottom) / 2f - photo.top))
            }
            compose.until("viewer")
            Shots.shot("chat-photo")
            compose.onNodeWithTag("viewer").performClick()
            compose.waitUntilDoesNotExist(hasTestTag("viewer"), 5_000)

            // The attach sheet: Camera, Photo library, Files (photos come
            // through the system's photo picker).
            compose.onNodeWithTag("attach").performClick()
            compose.until("attach-sheet")
            for (choice in listOf("attach-camera", "attach-library", "attach-files")) compose.onNodeWithTag(choice).assertExists()
            Shots.shot("attach")
            androidx.test.platform.app.InstrumentationRegistry.getInstrumentation().sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
            compose.waitUntilDoesNotExist(hasTestTag("attach-sheet"), 5_000)

            // The video call.
            compose.onNodeWithTag("video-call").performClick()
            compose.until("call")
            compose.until("self-view")
            Shots.shot("call")
            compose.onNodeWithTag("call-mic").performClick()
            Shots.shot("call-muted")
            compose.onNodeWithTag("call-end").performClick()
            compose.until("chat")

            if (!Shots.wide) {
                compose.onNodeWithTag("back").performClick()
                compose.until("nav")
            }
            compose.onNodeWithTag("nav:Calls").performClick()
            compose.until("calls")
            Shots.shot("calls")
            compose.onNodeWithTag("nav:Settings").performClick()
            compose.until("settings")
            Shots.shot("settings")
            compose.onNodeWithTag("nav:Chats").performClick()
            compose.onNodeWithTag("new-chat-button").performClick()
            compose.until("new-chat")
            compose.until("person:Ada Okafor")
            Shots.shot("new-chat")
        } }
    }

    /**
     * A group's call: the others in a grid of pages of four, whoever
     * speaks on the first page (the sample's fifth person, who speaks,
     * takes the place of one who has not), the rest a swipe away.
     */
    @Test
    fun groupCallGrid() {
        Shots.samples().use { Shots.guard("groupCallGrid") {
            compose.until("row:Family")
            compose.onNodeWithTag("row:Family").performClick()
            compose.until("chat")
            compose.onNodeWithTag("video-call").performClick()
            compose.until("call-grid")
            compose.until("call-tile-s5")
            compose.onNodeWithTag("call-tile-s5").assertIsDisplayed()
            compose.until("call-pages")
            Shots.shot("call-group")
            compose.onNodeWithTag("call-grid").performTouchInput { swipeLeft() }
            compose.until("call-tile-s2")
            compose.waitUntil(5_000) { runCatching { compose.onNodeWithTag("call-tile-s2").assertIsDisplayed() }.isSuccess }
            Shots.shot("call-group-page-two")
            compose.onNodeWithTag("call-end").performClick()
            compose.until("chat")
        } }
    }
}
