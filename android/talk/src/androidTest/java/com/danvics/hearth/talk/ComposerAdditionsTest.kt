package com.danvics.hearth.talk

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasStateDescription
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.down
import androidx.compose.ui.test.moveBy
import androidx.compose.ui.test.up
import androidx.compose.ui.geometry.Offset
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The composer's additions over the sample chats, with a screenshot of
 * each: the picker (stickers, a moving one, the search, GIFs, xkcd, and
 * `/xkcd` in the field), a link's preview over the field sent as a card,
 * the voice note's lock and its panel, a voice note transcribed, the
 * Calling state with the ringback until the other side answers.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class ComposerAdditionsTest {
    @get:Rule val compose = createEmptyComposeRule()

    private fun openAda() {
        compose.until("pinned:Ada Okafor")
        compose.onNodeWithTag("pinned:Ada Okafor").performClick()
        compose.until("field")
    }

    @Test
    fun picker() {
        Shots.samples().use { scenario -> Shots.guard("picker") {
            openAda()
            Shots.shot("chat-telegram")
            compose.onNodeWithTag("stickers").performClick()
            compose.until("picker-sticker:t302")
            compose.waitUntilAtLeastOneExists(hasTestTag("picker-sticker:t302"), 10_000)
            Shots.shot("picker-stickers")
            compose.onNodeWithTag("picker-search").performTextInput("heart")
            compose.until("picker-found")
            Shots.shot("picker-search")
            compose.onNodeWithTag("picker-sticker:t303").performClick()
            compose.waitUntilDoesNotExist(hasTestTag("picker"), 10_000)
            compose.onNodeWithTag("stickers").performClick()
            compose.until("picker-tab:Gifs")
            compose.onNodeWithTag("picker-tab:Gifs").performClick()
            compose.until("picker-gif:sample-ball")
            Shots.shot("picker-gifs")
            compose.onNodeWithTag("picker-gif:sample-ball").performClick()
            compose.waitUntilDoesNotExist(hasTestTag("picker"), 10_000)
            Shots.shot("picker-gif-sent")
            compose.onNodeWithTag("field").performClick().performTextInput("/xkcd 2")
            Shots.awaitSendAboveKeyboard(compose, scenario)
            compose.onNodeWithTag("field").assertTextEquals("/xkcd 2")
            compose.onNodeWithTag("send").assertIsDisplayed().performTouchInput { click() }
            compose.until("picker")
            compose.until("picker-comic:2")
            compose.onNodeWithTag("picker-tab:Xkcd").assertIsSelected()
            compose.onNodeWithTag("picker-search").assertTextEquals("2")
            Shots.shot("picker-xkcd")
            compose.onNodeWithTag("picker-comic:2").assertIsDisplayed().performClick()
            compose.waitUntilDoesNotExist(hasTestTag("picker"), 10_000)
            // The third sample send (after the sticker and GIF) is a picture.
            compose.until("picture:local-3")
            compose.onNodeWithTag("picture:local-3").assertIsDisplayed()
            compose.onNodeWithTag("field").assertTextEquals("")
        } }
    }

    @Test
    fun previewAndVoice() {
        Shots.samples().use { scenario -> Shots.guard("previewAndVoice") {
            openAda()
            compose.onNodeWithTag("field").performTextInput("See https://en.wikipedia.org/wiki/Kinder_Scout")
            compose.until("preview-strip")
            Shots.shot("preview-strip")
            compose.onNodeWithTag("send").performClick()
            compose.waitUntilAtLeastOneExists(hasTestTag("linkcard:local-1") or hasTestTag("linkcard:local-2"), 10_000)
            Shots.keyboardDown(compose, scenario, "messages")
            Shots.shot("preview-card")
            // The microphone held and slid up: locked.
            compose.onNodeWithTag("mic").performTouchInput {
                down(center)
                advanceEventTime(600)
                moveBy(Offset(0f, -300f), 400)
                advanceEventTime(400)
                up()
            }
            compose.until("locked")
            Thread.sleep(800)
            Shots.shot("voice-locked")
            compose.onNodeWithTag("discard").performClick()
            compose.waitUntilDoesNotExist(hasTestTag("locked"), 5_000)
            // A voice note's words, under its bubble.
            compose.onNodeWithTag("messages").performScrollToNode(hasTestTag("transcribe:ada-105"))
            compose.onNodeWithTag("transcribe:ada-105").performClick()
            // (The words are part of the bubble's merged node: found by them.)
            compose.waitUntilAtLeastOneExists(hasText("Running ten minutes late", substring = true), 20_000)
            Shots.shot("voice-transcript")
        } }
    }

    /** Grace's two voice notes back to back: the first played, the second
     *  follows by itself; each loses its unplayed dot as it starts. */
    @Test
    fun voiceRun() {
        Shots.samples().use { Shots.guard("voiceRun") {
            compose.until("row:Grace Bello")
            compose.onNodeWithTag("row:Grace Bello").performClick()
            // (The dots are inside the bubbles' merged nodes.)
            val dot = { key: String -> compose.onAllNodes(hasTestTag("unplayed:$key"), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }
            compose.waitUntil(20_000) { dot("grace-2") }
            Shots.shot("voice-run-unplayed")
            compose.onNodeWithTag("play:grace-1", useUnmergedTree = true).performClick()
            compose.waitUntil(10_000) { !dot("grace-1") }
            compose.waitUntil(15_000) { !dot("grace-2") }
            Shots.shot("voice-run-played")
        } }
    }

    @Test
    fun callingRingsUntilAnswered() {
        Shots.samples(answerAfterMs = 5_000).use { Shots.guard("callingRingsUntilAnswered") {
            openAda()
            compose.onNodeWithTag("voice-call").performClick()
            compose.until("call")
            compose.waitUntilAtLeastOneExists(hasTestTag("call") and hasStateDescription("ringing"), 5_000)
            compose.onNode(hasTestTag("call-time") and hasText("Calling", substring = true)).assertExists()
            Shots.shot("call-calling")
            compose.waitUntilDoesNotExist(hasTestTag("call") and hasStateDescription("ringing"), 15_000)
            compose.onNodeWithTag("call-end").performClick()
            compose.waitUntilDoesNotExist(hasTestTag("call"), 5_000)
        } }
    }
}
