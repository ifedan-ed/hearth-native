package com.danvics.hearth.talk

import android.content.Intent
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeDown
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.talk.app.TalkActivity
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The chat's column as docs/design.md draws it (Hearth Talk, "Bubbles"),
 * over the samples: Weekend trip, a group that holds one of everything
 * (runs of one sender with the name at the head and the picture and the
 * tail at the foot, a day's pill, a reply's quote, a card, a call, the
 * pinned bar, and Markdown: a heading, a numbered list, tasks, struck
 * words, a quote, a link, a table, code with Copy code), a picture of
 * each part of it; and a chat of 5,000 messages, opened and flung back
 * through.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class BubblesTest {
    @get:Rule val compose = createEmptyComposeRule()

    private fun bounds(tag: String) = compose.onNodeWithTag(tag).fetchSemanticsNode().boundsInRoot

    /** Scrolls the column to a message's line (its row's own node). */
    private fun reveal(key: String) {
        compose.onNodeWithTag("messages").performScrollToNode(hasTestTag("msg:$key"))
        compose.untilStill("msg:$key")
    }

    /** How many nodes carry [tag], among those a bubble merges into itself too. */
    private fun count(tag: String) = compose.onAllNodesWithTag(tag, useUnmergedTree = true).fetchSemanticsNodes().size

    @Test
    fun everyElement() {
        Shots.samples().use { Shots.guard("bubbles") {
            compose.until("row:Grace Bello")
            compose.onNodeWithTag("chat-list").performScrollToNode(hasTestTag("row:Weekend trip"))
            // The list's row: the name, two lines of the last message.
            assertEquals("the row's two lines of the last message", 1, count("preview:Weekend trip"))
            Shots.shot("bubbles-list")
            // The row's own click: at the list's foot the New chat button
            // can stand over the place a touch would land.
            compose.onNodeWithTag("row:Weekend trip").performSemanticsAction(androidx.compose.ui.semantics.SemanticsActions.OnClick)
            compose.until("messages")
            if (!Shots.wide) compose.waitUntilDoesNotExist(hasTestTag("chat-list"), 5_000)
            // The newest messages: one's own run, the pinned bar under the header.
            compose.until("pinned-bar")
            compose.until("msg:trip-12")
            Shots.shot("bubbles-newest")
            val column = bounds("messages")
            val (mine, before) = bounds("bubble:trip-12") to bounds("bubble:trip-11")
            assertTrue("one's own bubbles stand at the end: $mine in $column", column.right - mine.right < column.width * 0.1f)
            assertTrue("a bubble is at most four fifths of the column: $mine in $column", mine.width <= column.width * 0.8f + 1)
            assertTrue("a short bubble is as wide as its words: $before beside $mine", before.width < mine.width)
            assertTrue("a run's bubbles sit tight: $before over $mine", mine.top - before.bottom < before.height * 0.2f)

            // Code: Copy code says it copied, then is Copy code again.
            reveal("trip-10")
            compose.onNode(hasContentDescription("Copy code")).assertExists()
            compose.onNodeWithTag("code-copy").performClick()
            compose.waitUntilAtLeastOneExists(hasContentDescription("Copied"), 3_000)
            // The second and a half it says so is the test clock's, which a
            // wait moves on by a frame at a time: a slow emulator drew too
            // few of them in the seconds given.
            compose.mainClock.advanceTimeBy(1_600)
            compose.waitUntilAtLeastOneExists(hasContentDescription("Copy code"), 5_000)
            reveal("trip-9")
            assertEquals("the table is drawn", 1, count("table"))
            Shots.shot("bubbles-table-code")

            // The plan: a heading, a numbered list, tasks; a quote with a link.
            reveal("trip-7")
            Shots.shot("bubbles-markdown")

            // The first day, from its end back (at the largest text only a
            // few of its lines are in the column at once): the call, the
            // card, the reply's quote, then a run under its sender's name
            // with the picture at its foot, and the day's pill.
            reveal("trip-6")
            assertEquals("the call is a bubble", 1, count("call:trip-6"))
            reveal("trip-4")
            assertEquals("the card is drawn", 1, count("card"))
            reveal("trip-3")
            assertTrue("the reply's quote is drawn", count("quote") > 0)
            reveal("trip-2")
            assertTrue("the picture stands by the run's last bubble", bounds("avatar:trip-2").height > 0f)
            reveal("trip-1")
            assertEquals("the run's first bubble has its sender's name", 1, count("sender:trip-1"))
            assertEquals("the run's second bubble has no name", 0, count("sender:trip-2"))
            assertEquals("no picture beside the run's first bubble", 0f, bounds("avatar:trip-1").height)
            val theirs = bounds("bubble:trip-1")
            assertTrue("others' bubbles stand at the start: $theirs in $column", theirs.left - column.left < column.width * 0.2f)
            assertTrue("a day's pill", count("day") > 0)
            Shots.shot("bubbles-first-day")
        } }
    }

    /**
     * A chat of 5,000 messages opens at its newest, and flinging back
     * through its history reads older pages in. (How smoothly is measured
     * by the lane, in real time: ci/lanes/android.sh, talk_scroll. Here
     * the frames follow the test's own clock.)
     */
    @Test
    fun aLongChatOpensAndPagesBack() {
        val ctx = InstrumentationRegistry.getInstrumentation().targetContext
        val launch = Intent(ctx, TalkActivity::class.java).putExtra("hearth.talk.samples", true).putExtra("hearth.talk.samples.long", 5000)
        ActivityScenario.launch<TalkActivity>(launch).use { Shots.guard("long") {
            compose.until("row:Kemi Alabi")
            val tapped = System.nanoTime()
            compose.onNodeWithTag("row:Kemi Alabi").performClick()
            compose.until("msg:long-4999")
            Shots.note("long", "messages 5000; opened in ${(System.nanoTime() - tapped) / 1_000_000} ms")
            Shots.shot("long-newest")
            repeat(FLINGS) {
                compose.onNodeWithTag("messages").performTouchInput { swipeDown(durationMillis = 120) }
                compose.waitForIdle()
            }
            Shots.shot("long-history")
            assertEquals("the newest message is far below", 0, compose.onAllNodesWithTag("msg:long-4999").fetchSemanticsNodes().size)
            // Older pages came: a message from before the first 50 is in the column.
            val tag = androidx.compose.ui.semantics.SemanticsProperties.TestTag
            val lines = androidx.compose.ui.test.SemanticsMatcher("a line of the long chat") { tag in it.config && it.config[tag].startsWith("msg:long-") }
            val oldest = compose.onAllNodes(lines).fetchSemanticsNodes().mapNotNull { it.config[tag].removePrefix("msg:long-").toIntOrNull() }.minOrNull()
            assertTrue("flinging read older pages (oldest on screen: $oldest)", oldest != null && oldest < 4950)
        } }
    }

    private companion object {
        const val FLINGS = 30
    }
}
