package com.danvics.hearth.talk

import android.content.Intent
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.hasAnyDescendant
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.signin.ServerChoice
import com.danvics.hearth.talk.app.TalkActivity
import org.junit.Assert.assertFalse
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Standard rooms against the stand-in, through the core: a group made from
 * New chat (a group is Standard unless Encrypted is picked) and marked in
 * its header and in the list (an Encrypted chat is not); "@Copilot"
 * answered by the server under the Copilot's name with the bot mark; what
 * only the server writes (a webhook's line, a guest's, a poll, a refusal)
 * and a vote on the poll counted.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class StandardRoomTest {
    @get:Rule val compose = createEmptyComposeRule()

    /** Signed out, whatever an earlier flow left (one failure never cascades). */
    @org.junit.Before fun clean() = Shots.signedOut()

    @Test
    fun aStandardGroupWithTheCopilotAndBots() {
        val ctx = InstrumentationRegistry.getInstrumentation().targetContext
        ServerChoice.choose(ctx, Shots.origin)
        ActivityScenario.launch<TalkActivity>(Intent(ctx, TalkActivity::class.java)).use { Shots.guard("standard") {
            compose.until("login")
            compose.onNodeWithTag("login").performTextInput("demo")
            compose.onNodeWithTag("password").performTextInput("demo")
            compose.onNodeWithTag("password").performImeAction()
            compose.until("row:Ben Okafor")
            assertFalse("an Encrypted chat is not marked", marked("standard:Ben Okafor"))

            // New chat: Encrypted unless Standard is picked; New group.
            compose.onNodeWithTag("new-chat-button").performClick()
            compose.until("new-chat")
            compose.onNodeWithTag("kind:encrypted").assertIsSelected()
            compose.onNodeWithTag("new-group").performClick()
            compose.until("new-group")
            compose.onNodeWithTag("kind:standard").assertIsSelected()
            compose.onNodeWithTag("group-name").performTextInput("Team")
            compose.onNodeWithTag("people-search").performTextInput("gra")
            compose.until("pick:Grace Hopper")
            compose.onNodeWithTag("pick:Grace Hopper").performClick()
            Shots.shot("standard-new-group")
            compose.onNodeWithTag("group-create").performClick()

            // The chat: its header's mark; the Copilot answers as the server.
            compose.until("chat")
            compose.until("standard-mark")
            Shots.shot("standard-chat")
            compose.onNodeWithTag("field").performTextInput("@Copilot when does the train leave?")
            Shots.send(compose)
            compose.waitUntilAtLeastOneExists(hasText("The train leaves at 9:40."), 30_000)
            // Its writer line: the Copilot's name with the bot mark.
            compose.waitUntilAtLeastOneExists(
                hasTestTagPrefix("writer:") and hasAnyDescendant(hasText("Copilot")) and hasAnyDescendant(hasContentDescription("Bot")),
                10_000,
            )
            Shots.shot("standard-copilot")

            // What only the server writes, and a vote.
            Shots.post("/standin/talk/bots", """{"name":"Team"}""")
            // The newest (the refusal) at the foot: the column followed the
            // batch. The others are scrolled to (the lazy column composes
            // only what is near the screen).
            compose.waitUntilAtLeastOneExists(hasText("Copilot is not available right now."), 30_000)
            Shots.shot("standard-bots-arrived")
            compose.onNodeWithTag("messages").performScrollToNode(hasText("Hello from the front desk"))
            compose.waitUntilAtLeastOneExists(hasTestTagPrefix("writer:") and hasAnyDescendant(hasText("Guest")), 10_000)
            compose.onNodeWithTag("messages").performScrollToNode(hasText("Build 412 passed"))
            compose.waitUntilAtLeastOneExists(hasTestTagPrefix("writer:") and hasAnyDescendant(hasText("CI")), 10_000)
            compose.onNodeWithTag("messages").performScrollToNode(hasTestTag("poll-option:1"))
            compose.onNodeWithTag("poll-option:1").performClick()
            // The count's tag is inside the clickable answer, whose node
            // merges it away: it is read in the unmerged tree.
            compose.waitUntil(20_000) {
                runCatching { compose.onNodeWithTag("poll-votes:1", useUnmergedTree = true).assertTextEquals("1") }.isSuccess
            }
            Shots.shot("standard-bots")

            // The list: the new group's mark.
            if (!Shots.wide) compose.onNodeWithTag("back").performClick()
            compose.waitUntil(20_000) { marked("standard:Team") }
            Shots.shot("standard-list")

            // Leaving from the chat's details is asked first; Leave then
            // leaves, and the group is gone from the list.
            if (!Shots.wide) {
                compose.onNodeWithTag("row:Team").performClick()
                compose.until("chat")
            }
            compose.onNodeWithTag("header-details").performClick()
            compose.until("details")
            compose.onNodeWithTag("details").performScrollToNode(hasTestTag("details-leave"))
            compose.onNodeWithTag("details-leave").performClick()
            compose.until("leave-confirm")
            Shots.shot("standard-leave-asks")
            compose.onNodeWithTag("leave-confirm").performClick()
            compose.waitUntilDoesNotExist(hasTestTag("row:Team"), 20_000)
        } }
    }

    /**
     * Two direct chats with one person (Hearth keeps one Standard and one
     * Encrypted a pair): New chat with Standard picked, for the person the
     * Encrypted chat is with, makes a second chat rather than opening the
     * first; the list then marks both (the open lock, and the closed lock
     * the Encrypted one has only beside its twin), and each row opens its
     * own chat. The stand-in is reset after (the other tests start from
     * one chat with Ben).
     */
    @Test
    fun twoDirectChatsWithOnePersonAreToldApart() {
        val ctx = InstrumentationRegistry.getInstrumentation().targetContext
        ServerChoice.choose(ctx, Shots.origin)
        try {
            ActivityScenario.launch<TalkActivity>(Intent(ctx, TalkActivity::class.java)).use { Shots.guard("twins") {
                compose.until("login")
                compose.onNodeWithTag("login").performTextInput("demo")
                compose.onNodeWithTag("password").performTextInput("demo")
                compose.onNodeWithTag("password").performImeAction()
                compose.until("row:Ben Okafor")
                assertFalse("a lone Encrypted chat is not marked", marked("encrypted:Ben Okafor"))

                // (The stand-in's people search names user 4 Grace Hopper;
                // Talk knows the same person as Ben Okafor.)
                compose.onNodeWithTag("new-chat-button").performClick()
                compose.until("new-chat")
                compose.onNodeWithTag("kind:standard").performClick()
                compose.onNodeWithTag("people-search").performTextInput("gra")
                compose.until("person:Grace Hopper")
                compose.onNodeWithTag("person:Grace Hopper").performClick()
                compose.until("chat")
                compose.until("standard-mark")
                Shots.shot("twins-standard-chat")

                if (!Shots.wide) compose.onNodeWithTag("back").performClick()
                compose.waitUntil(20_000) { marked("standard:Ben Okafor") && marked("encrypted:Ben Okafor") }
                compose.until("row:Ben Okafor:encrypted")
                Shots.shot("twins-list")

                // Each row opens its own chat: the Encrypted one has no mark.
                compose.onNodeWithTag("row:Ben Okafor:encrypted").performClick()
                compose.until("chat")
                compose.waitUntil(10_000) { compose.onAllNodesWithTag("standard-mark").fetchSemanticsNodes().isEmpty() }
                Shots.shot("twins-encrypted-chat")
                if (!Shots.wide) compose.onNodeWithTag("back").performClick()
                compose.until("row:Ben Okafor")
                compose.onNodeWithTag("row:Ben Okafor").performClick()
                compose.until("standard-mark")
            } }
        } finally {
            Shots.post("/standin/reset", "{}")
        }
    }

    /**
     * A chat's Standard mark in the list: read in the unmerged tree, as
     * the clickable row merges its children's tags away.
     */
    private fun marked(tag: String) =
        compose.onAllNodesWithTag(tag, useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    /** A node whose test tag starts with [prefix] (a message's writer line). */
    private fun hasTestTagPrefix(prefix: String) = androidx.compose.ui.test.SemanticsMatcher("tag starts with $prefix") {
        val tag = androidx.compose.ui.semantics.SemanticsProperties.TestTag
        tag in it.config && it.config[tag].startsWith(prefix)
    }
}
