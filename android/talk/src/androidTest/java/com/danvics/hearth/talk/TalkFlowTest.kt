package com.danvics.hearth.talk

import androidx.compose.ui.test.ExperimentalTestApi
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
            // The column can still move after the scroll: the keyboard from
            // sending is still up, and its last resize settles the list to
            // its foot, taking the photo out of the tree before the tap (the
            // Dell's and GitHub's dark look, 2026-12-03; EAS's light look,
            // 2026-12-04, where it went between the check and the tap). The
            // scroll and the tap are repeated, half a second apart, until
            // the tap lands; the last try's failure is the test's.
            for (attempt in 1..5) {
                compose.onNodeWithTag("messages").performScrollToNode(hasTestTag("picture:ada-103"))
                compose.waitForIdle()
                val tapped = runCatching { compose.onNodeWithTag("picture:ada-103").performClick() }
                if (tapped.isSuccess) break
                if (attempt == 5) tapped.getOrThrow()
                Thread.sleep(500)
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
}
