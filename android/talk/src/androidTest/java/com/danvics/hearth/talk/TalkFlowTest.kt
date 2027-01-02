package com.danvics.hearth.talk

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasAnyDescendant
import androidx.compose.ui.test.hasStateDescription
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isSelected
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.pinch
import androidx.compose.ui.test.swipe
import androidx.compose.ui.test.swipeLeft
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.danvics.hearth.talk.samples.SampleCall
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
     * it (a box, a stroke, a word), and goes back to the call. The sample
     * call hands over the web's packets.
     */
    @Test
    fun breakoutAndBoard() {
        Shots.samples(breakout = 2).use { Shots.guard("breakoutAndBoard") {
            compose.until("pinned:Family")
            compose.onNodeWithTag("pinned:Family").performClick()
            compose.until("voice-call")
            compose.onNodeWithTag("voice-call").performClick()
            // The room's board takes the screen as it comes.
            compose.until("call-board")
            compose.onNode(hasTestTag("call-board") and hasStateDescription("3 shapes")).assertExists()
            compose.waitUntilAtLeastOneExists(hasTestTag("call-said") and hasAnyDescendant(hasText("Five minutes left")), 10_000)
            Shots.shot("call-breakout-board")
            compose.onNodeWithTag("board-back").performClick()
            compose.waitUntilDoesNotExist(hasTestTag("call-board"), 5_000)
            compose.until("call-room")
            compose.onNode(hasTestTag("call-room") and hasText("Room 2", substring = true)).assertExists()
            compose.onNodeWithTag("call-end").performClick()
            compose.waitUntilDoesNotExist(hasTestTag("call"), 5_000)
        } }
    }

    /**
     * Drawing on a call's whiteboard: opened from the phone, the other side
     * draws a circle on it (SampleCall), the person a line, which the other
     * side has too, and erases it on both; an arrow and words; two fingers
     * move the board and draw nothing; the microphone; Save puts a card in
     * the chat; back to the call, where the video shows again.
     */
    @Test
    fun drawOnTheBoard() {
        Shots.samples().use { Shots.guard("drawOnTheBoard") {
            compose.until("pinned:Ada Okafor")
            compose.onNodeWithTag("pinned:Ada Okafor").performClick()
            compose.until("video-call")
            compose.onNodeWithTag("video-call").performClick()
            compose.until("call-board-toggle")
            compose.onNodeWithTag("call-board-toggle").performClick()
            fun shapes(n: Int) {
                val words = if (n == 1) "1 shape" else "$n shapes"
                compose.waitUntilAtLeastOneExists(hasTestTag("call-board") and hasStateDescription(words), 5_000)
                // The other side's board comes to the same.
                compose.waitUntil(5_000) { SampleCall.last?.otherBoard?.scene()?.shapes?.size == n }
            }
            shapes(1)
            compose.onNodeWithTag("self-view").assertDoesNotExist()
            val board = compose.onNodeWithTag("call-board")
            board.performTouchInput { swipe(Offset(width * 0.2f, height * 0.6f), Offset(width * 0.8f, height * 0.7f), 400) }
            shapes(2)
            val line = SampleCall.last!!.otherBoard.scene().shapes.first { it.kind == "freedraw" }
            assert(line.points.size > 2 && line.width > line.height) { "the line as the other side has it: $line" }
            Shots.shot("call-board-line")
            compose.onNodeWithTag("board-eraser").performClick()
            // From below the other side's circle, across the line.
            board.performTouchInput { swipe(Offset(width * 0.5f, height * 0.8f), Offset(width * 0.5f, height * 0.6f), 300) }
            shapes(1)

            compose.onNodeWithTag("board-shapes").performClick()
            compose.until("board-arrow")
            Shots.shot("call-board-shapes")
            compose.onNodeWithTag("board-arrow").performClick()
            compose.onNodeWithTag("board-colour").performClick()
            compose.until("board-#e03131")
            compose.onNodeWithTag("board-#e03131").performClick()
            board.performTouchInput { swipe(Offset(width * 0.3f, height * 0.6f), Offset(width * 0.7f, height * 0.5f), 300) }
            shapes(2)
            compose.onNodeWithTag("board-text").performClick()
            board.performTouchInput { click(Offset(width * 0.2f, height * 0.8f)) }
            compose.until("board-words")
            compose.onNodeWithTag("board-words").performTextInput("Ideas")
            compose.onNodeWithTag("board-words-done").performClick()
            shapes(3)
            // Two fingers, with the pen chosen: nothing is drawn.
            compose.onNodeWithTag("board-pen").performClick()
            board.performTouchInput { pinch(center - Offset(50f, 0f), center - Offset(150f, 40f), center + Offset(50f, 0f), center + Offset(150f, 40f)) }
            shapes(3)
            Shots.shot("call-board-drawn")
            // The phone goes dark (or light) in the middle of it: the screen
            // is made anew, the board and what is on it stay.
            Shots.night(!Shots.isNight)
            shapes(3)
            Shots.shot("call-board-other-look")
            Shots.night(!Shots.isNight)
            shapes(3)

            compose.onNodeWithTag("board-mic").performClick()
            compose.waitUntilAtLeastOneExists(hasTestTag("board-mic") and isSelected(), 5_000)
            compose.onNodeWithTag("board-save").performClick()
            compose.waitUntilAtLeastOneExists(hasTestTag("board-status") and hasText("Whiteboard saved to the chat"), 10_000)
            compose.onNodeWithTag("board-back").performClick()
            compose.until("self-view")
            compose.onNodeWithTag("call-end").performClick()
            compose.until("chat")
            compose.waitUntilAtLeastOneExists(hasText("Whiteboard"), 5_000)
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
            compose.onNodeWithTag("pinned:Ada Okafor").performClick()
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
            compose.onNode(hasText("On my way")).performTouchInput { longClick() }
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
            compose.until("pinned:Family")
            compose.onNodeWithTag("pinned:Family").performClick()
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
