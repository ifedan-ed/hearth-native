package com.danvics.hearth.talk

import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeDown
import androidx.compose.ui.test.swipeRight
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Touch and hold, as Maintainer asked for it (2026-12-08: "You can't
 * touch-hold a chat to delete, add to pin etc."), over the sample chats:
 * a chat held in the list (Pin, Mute, Read, Leave); a message held
 * (Reply, Reply in thread, React, Copy, Edit, Pin, Forward, Select,
 * Delete), pinned into the chat's bar, edited, answered in a thread, chosen
 * with others; and pulled to reply. A screenshot of each.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class ChatActionsTest {
    @get:Rule val compose = createEmptyComposeRule()

    @Test
    fun holdAChatAndItsMessages() {
        Shots.samples().use { Shots.guard("holdAChatAndItsMessages") {
            compose.until("row:Grace Bello")
            // A chat held in the list: its sheet; Pin moves it up.
            compose.onNodeWithTag("row:Grace Bello").performTouchInput { longClick() }
            compose.until("room-actions")
            Shots.shot("list-held")
            compose.onNodeWithTag("room-pin").performClick()
            compose.until("pinned:Grace Bello")

            // A message held: every action.
            compose.onNodeWithTag("pinned:Ada Okafor").performClick()
            compose.until("messages")
            compose.onNodeWithTag("field").performTextInput("Pin me")
            Shots.send(compose)
            compose.waitUntilAtLeastOneExists(hasText("Pin me"), 5_000)
            compose.untilStill("messages")
            compose.onNode(hasText("Pin me")).performTouchInput { longClick() }
            compose.until("action-pin")
            for (tag in listOf("action-reply", "action-thread", "action-copy", "action-edit", "action-forward", "action-select", "action-delete")) {
                compose.until(tag)
            }
            Shots.shot("chat-held")
            compose.onNodeWithTag("action-pin").performClick()
            compose.until("pinned-bar")
            compose.waitUntilAtLeastOneExists(hasTestTag("pinned-bar") and hasText("Pin me", substring = true), 5_000)
            Shots.shot("chat-pinned")

            // Edit: the words in the field, sent as the message's new words.
            compose.onNode(hasText("Pin me") and !hasTestTag("pinned-bar")).performTouchInput { longClick() }
            compose.until("action-edit")
            compose.onNodeWithTag("action-edit").performClick()
            compose.until("edit-bar")
            Shots.shot("chat-editing")
            // The cursor is after the message's words: what is typed next
            // follows them (it was at the start, and went in front).
            compose.waitUntil(5_000) {
                val at = compose.onNodeWithTag("field").fetchSemanticsNode().config
                    .getOrNull(androidx.compose.ui.semantics.SemanticsProperties.TextSelectionRange)
                at != null && at.collapsed && at.start == "Pin me".length
            }
            compose.onNodeWithTag("field").performTextClearance()
            compose.onNodeWithTag("field").performTextInput("Pinned words")
            Shots.send(compose)
            compose.waitUntilDoesNotExist(hasTestTag("edit-bar"), 5_000)
            compose.waitUntilAtLeastOneExists(hasTestTag("pinned-bar") and hasText("Pinned words", substring = true), 5_000)

            // Reply in thread: the thread over the chat, the root's count.
            compose.untilStill("messages")
            compose.onNode(hasText("Pinned words") and !hasTestTag("pinned-bar")).performTouchInput { longClick() }
            compose.until("action-thread")
            compose.onNodeWithTag("action-thread").performClick()
            compose.until("thread")
            compose.onNodeWithTag("thread-field").performTextInput("In a thread")
            compose.onNodeWithTag("thread-send").performClick()
            compose.waitUntilAtLeastOneExists(hasText("In a thread"), 5_000)
            Shots.shot("thread")
            compose.onNodeWithTag("thread-back").performClick()
            compose.waitUntilAtLeastOneExists(hasText("1 reply"), 5_000)
            Shots.shot("chat-thread-count")

            // Select: chosen, then closed.
            compose.untilStill("messages")
            compose.onNode(hasText("Pinned words") and !hasTestTag("pinned-bar")).performTouchInput { longClick() }
            compose.until("action-select")
            compose.onNodeWithTag("action-select").performClick()
            compose.until("selection")
            compose.waitUntilAtLeastOneExists(hasTestTag("selection-count") and hasText("1 selected"), 5_000)
            Shots.shot("chat-selecting")
            compose.onNodeWithTag("selection-close").performClick()
            compose.waitUntilDoesNotExist(hasTestTag("selection"), 5_000)

            // Pulled to the side: a reply to it.
            compose.untilStill("messages")
            compose.onNode(hasText("Pinned words") and !hasTestTag("pinned-bar")).performTouchInput { swipeRight() }
            compose.until("reply-bar")
            Shots.shot("chat-swiped-reply")

            // Delete asks once, for one message and for those chosen; a
            // deleted one leaves no line.
            compose.untilStill("messages")
            compose.onNode(hasText("Pinned words") and !hasTestTag("pinned-bar") and !hasTestTag("reply-bar") and !hasAnyAncestor(hasTestTag("reply-bar")))
                .performTouchInput { longClick() }
            compose.until("action-delete")
            compose.onNodeWithTag("action-delete").performScrollTo().performClick()
            compose.until("delete-everyone")
            compose.until("delete-me")
            Shots.shot("chat-delete-asks")
            compose.onNodeWithTag("delete-cancel").performClick()
            compose.waitUntilDoesNotExist(hasTestTag("delete-me"), 5_000)
            compose.untilStill("messages")
            compose.onNode(hasText("Pinned words") and !hasTestTag("pinned-bar") and !hasAnyAncestor(hasTestTag("reply-bar")))
                .performTouchInput { longClick() }
            compose.until("action-select")
            compose.onNodeWithTag("action-select").performScrollTo().performClick()
            compose.until("selection")
            compose.onNodeWithTag("selection-delete").performClick()
            compose.until("delete-everyone")
            Shots.shot("chat-delete-chosen-asks")
            compose.onNodeWithTag("delete-everyone").performClick()
            compose.waitUntilDoesNotExist(hasTestTag("selection"), 5_000)
            compose.waitUntilDoesNotExist(hasText("Deleted"), 5_000)
        } }
    }

    /** A chat's details (mute, members, photos) and Find in chat. */
    @Test
    fun detailsAndFind() {
        Shots.samples().use { Shots.guard("detailsAndFind") {
            compose.until("pinned:Ada Okafor")
            compose.onNodeWithTag("pinned:Ada Okafor").performClick()
            compose.until("messages")
            // Find in chat: the field, the matches, a tap goes to one.
            compose.onNodeWithTag("find").performClick()
            compose.until("find-field")
            compose.onNodeWithTag("find-field").performTextInput("cool box")
            compose.until("found")
            Shots.shot("chat-find")
            compose.onNodeWithTag("find-close").performClick()
            compose.waitUntilDoesNotExist(hasTestTag("find-bar"), 5_000)
            // Details: Mute, the members, the photos sent.
            compose.onNodeWithTag("header-details").performClick()
            compose.until("details")
            compose.until("details-mute")
            Shots.shot("chat-details")
            compose.onNodeWithTag("details-mute").performClick()
            compose.onNodeWithTag("details").performScrollToNode(hasTestTag("media-tab:Media"))
            Shots.shot("chat-details-media")
            compose.onNodeWithTag("details-back").performClick()
            compose.waitUntilDoesNotExist(hasTestTag("details"), 5_000)
        } }
    }
    /** Send later: held Send, a time, the chat's scheduled messages
     *  (changed, then sent at once). */
    @Test
    fun sendLater() {
        Shots.samples().use { scenario -> Shots.guard("sendLater") {
            compose.until("pinned:Ada Okafor")
            compose.onNodeWithTag("pinned:Ada Okafor").performClick()
            compose.until("messages")
            compose.onNodeWithTag("field").performClick().performTextInput("Happy birthday!")
            Shots.awaitSendAboveKeyboard(compose, scenario)
            compose.onNodeWithTag("send").performTouchInput { longClick() }
            compose.until("later-menu")
            Shots.shot("chat-send-later")
            compose.onAllNodesWithTag("later-preset")[0].performClick()
            compose.waitUntilDoesNotExist(hasTestTag("later-menu"), 5_000)
            // The chat's details list it; changed, then sent now.
            compose.onNodeWithTag("header-details").performClick()
            compose.until("details-scheduled")
            compose.onNodeWithTag("details-scheduled").performClick()
            compose.until("later:Happy birthday!")
            Shots.shot("chat-scheduled")
            compose.onNodeWithTag("later-edit").performClick()
            compose.until("later-text")
            compose.onNodeWithTag("later-text").performTextClearance()
            compose.onNodeWithTag("later-text").performTextInput("Happy birthday, Ada!")
            compose.onNodeWithTag("later-save").performClick()
            compose.until("later:Happy birthday, Ada!")
            compose.onNodeWithTag("later-now").performClick()
            compose.waitUntilDoesNotExist(hasTestTag("later:Happy birthday, Ada!"), 5_000)
            compose.onNodeWithTag("later-list-sheet").performTouchInput { swipeDown() }
            compose.waitUntilAtLeastOneExists(hasText("Happy birthday, Ada!"), 5_000)
        } }
    }
}
