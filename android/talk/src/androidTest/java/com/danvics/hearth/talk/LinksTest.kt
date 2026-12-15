package com.danvics.hearth.talk

import android.app.Instrumentation
import android.content.Intent
import android.content.IntentFilter
import android.view.KeyEvent
import android.view.accessibility.AccessibilityWindowInfo
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeDown
import androidx.compose.ui.unit.dp
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Links in messages (Maintainer, 2026-12-09: "Can't even display links
 * well"), in the samples' Design team chat: a short link, a tracking link
 * of over 300 characters (drawn shortened), a link inside a sentence, mail
 * and telephone links, names with underscores and a long word with no
 * break. The newest message stands above the bar, with the keyboard down
 * and up; no bubble is wider than the screen; at the chat's top the first
 * message is below the header; a message held offers its link's Open, Copy
 * and Share; a link tapped is opened. A screenshot of each.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class LinksTest {
    @get:Rule val compose = createEmptyComposeRule()
    private val instrumentation get() = InstrumentationRegistry.getInstrumentation()

    @Test
    fun linksInMessages() {
        Shots.samples().use { Shots.guard("linksInMessages") {
            compose.until("pinned:Design team")
            compose.onNodeWithTag("pinned:Design team").performClick()
            compose.until("messages")
            compose.until("bubble:link-7")
            compose.untilStill("bubble:link-7")
            Shots.shot("links-newest")
            aboveBar("with the keyboard down")
            // The group's size under its name.
            compose.waitUntilAtLeastOneExists(hasTestTag("presence") and androidx.compose.ui.test.hasText("5 members"), 5_000)

            // The keyboard up (when this device shows one), then down.
            compose.onNodeWithTag("field").performClick()
            if (runCatching { compose.waitUntil(4_000) { keyboardShown() } }.isSuccess) {
                compose.untilStill("bubble:link-7")
                aboveBar("with the keyboard up")
                Shots.shot("links-keyboard")
                instrumentation.sendKeyDownUpSync(KeyEvent.KEYCODE_BACK)
                compose.waitUntil(5_000) { !keyboardShown() }
                compose.untilStill("bubble:link-7")
                aboveBar("with the keyboard down again")
            } else {
                Shots.note("links", "no software keyboard on this device")
            }

            // Every bubble within the screen; the tracking link a few
            // lines, not the screen.
            val screen = bounds("chat")
            for (i in 7 downTo 1) {
                compose.onNodeWithTag("messages").performScrollToNode(hasTestTag("bubble:link-$i"))
                val b = bounds("bubble:link-$i")
                assertTrue("bubble:link-$i is within the screen: $b in $screen", b.left >= screen.left && b.right <= screen.right)
                if (i == 2) assertTrue("the long link is drawn shortened: $b", b.height < screen.height / 2)
            }
            // The chat's top: the first message is below the header.
            compose.onNodeWithTag("messages").performTouchInput { swipeDown() }
            compose.untilStill("bubble:link-1")
            val first = bounds("bubble:link-1")
            val header = bounds("header-details")
            assertTrue("the first message ($first) starts below the header ($header)", first.top >= header.bottom)
            Shots.shot("links-top")

            // Held: the link's own actions lead the sheet; Copy closes it.
            compose.onNodeWithTag("bubble:link-1").performTouchInput { longClick() }
            for (tag in listOf("action-link-open:0", "action-link-copy:0", "action-link-share:0", "action-reply")) compose.until(tag)
            Shots.shot("links-held")
            compose.onNodeWithTag("action-link-copy:0").performClick()
            compose.waitUntilDoesNotExist(hasTestTag("actions"), 5_000)

            // Tapped: the link is opened (the start of the app or browser
            // tab that takes it is caught here, so the test stays in Talk).
            val views = IntentFilter(Intent.ACTION_VIEW).apply {
                addDataScheme("https")
                addCategory(Intent.CATEGORY_BROWSABLE)
                addCategory(Intent.CATEGORY_DEFAULT)
            }
            val monitor = instrumentation.addMonitor(views, Instrumentation.ActivityResult(0, null), true)
            try {
                compose.untilStill("bubble:link-1")
                // On the link's first letters (the bubble's middle can be
                // the end of a short second line at the largest text): in
                // the bubble's words, under its sender's name.
                compose.onNode(hasTestTag("linked-text") and hasAnyAncestor(hasTestTag("bubble:link-1")), useUnmergedTree = true)
                    .performTouchInput { click(Offset(16.dp.toPx(), 10.dp.toPx())) }
                compose.waitUntil(5_000) { monitor.hits > 0 }
                assertEquals(1, monitor.hits)
            } finally {
                instrumentation.removeMonitor(monitor)
            }
        } }
    }

    /** The newest message's bubble lies whole above the bottom bar. */
    private fun aboveBar(whenIs: String) {
        val bubble = bounds("bubble:link-7")
        val bar = bounds("attach")
        assertTrue("the newest message ($bubble) is above the bar ($bar) $whenIs", bubble.bottom <= bar.top)
    }

    private fun bounds(tag: String): Rect = compose.onNodeWithTag(tag).fetchSemanticsNode().boundsInRoot

    /** A software keyboard's window is on the screen. */
    private fun keyboardShown(): Boolean =
        instrumentation.uiAutomation.windows.any { it.type == AccessibilityWindowInfo.TYPE_INPUT_METHOD }
}
