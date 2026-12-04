package com.danvics.hearth

import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.danvics.hearth.Flows.WAIT
import com.danvics.hearth.Flows.goTo
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.until
import com.danvics.hearth.app.Timings
import com.danvics.hearth.copilot.CopilotModel
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The Copilot, native, signed in as demo against the stand-in's chats and
 * its scripted answer: the button on the leading side of Home, Files,
 * Notes and the Library; a question asked, the one live line with its
 * step, the Summary while it works and when done (no failed step), the
 * answer with its source chip and its page's card, the source opening the
 * file in Files, the list of chats, Settings' Show steps. Every screen is
 * kept (phone and tablet, light, dark, large text); the list's and the
 * stream's spans are recorded.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class CopilotFlowTest {
    @get:Rule val compose = createEmptyComposeRule()

    @Before fun clean() {
        Device.signedOut()
        Device.resetStandin()
    }

    private fun shown(tag: String) = compose.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty()

    @Test
    fun askWatchTheStepsAndReadTheAnswer() {
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
            // The button leads every main place's bar.
            compose.until("copilot")
            Device.shot("copilot-home-button")
            compose.goTo("nav:files")
            compose.until("copilot")
            compose.goTo("nav:notes")
            compose.until("copilot")
            compose.goTo("nav:library")
            compose.until("copilot")
            compose.goTo("nav:home")

            // A question: slow enough to see the line move.
            Device.web("POST", "/standin/copilot", """{"delay_ms":160}""")
            compose.until("copilot")
            compose.onNodeWithTag("copilot").performClick()
            compose.until("copilot-field")
            Device.shot("copilot-new-chat")
            compose.onNodeWithTag("copilot-field").performTextInput("Make a page from my welcome file")
            // Send turns on with the words; a slow first frame can lag the
            // typing, and a tap on it still off does nothing.
            compose.waitUntil(WAIT) {
                compose.onNodeWithTag("copilot-send").fetchSemanticsNode().config.getOrNull(SemanticsProperties.Disabled) == null
            }
            compose.onNodeWithTag("copilot-send").performClick()
            compose.until("copilot-working")
            Device.shot("copilot-working")
            // The Summary, live: it moves on while open.
            compose.onNodeWithTag("copilot-working").performClick()
            compose.until("copilot-summary")
            Device.shot("copilot-summary-live")
            compose.onNodeWithTag("copilot-summary-close").performClick()
            compose.waitUntil(WAIT) { !shown("copilot-summary") }

            // Done: the answer replaces the line; Summary among its actions.
            compose.waitUntil(30_000) { shown("copilot-summary-open") }
            check(!shown("copilot-working")) { "the line stayed after the answer" }
            compose.until("copilot-answer")
            Device.shot("copilot-answer")
            compose.onNodeWithTag("copilot-turns").performScrollToNode(hasTestTag("copilot-card-page"))
            Device.shot("copilot-page-card")
            // The answer's actions may sit off screen below the card (and
            // the keyboard): brought into view before the tap.
            compose.onNodeWithTag("copilot-turns").performScrollToNode(hasTestTag("copilot-summary-open"))
            compose.onNodeWithTag("copilot-summary-open").performClick()
            compose.until("copilot-summary")
            Device.shot("copilot-summary")
            compose.onNodeWithTag("copilot-summary-close").performClick()
            compose.waitUntil(WAIT) { !shown("copilot-summary") }
            Timings.last(CopilotModel.DRAWN_SPAN)?.let { Device.record("copilot-stream-drawn-debug", it) }

            // The list of chats: the new one first among Hearth's.
            // Phones: the bar's Chats button; tablets show it beside the chat.
            val phone = shown("copilot-list")
            if (phone) compose.onNodeWithTag("copilot-list").performClick()
            compose.until("copilot-chats")
            compose.waitForIdle()
            Timings.last(CopilotModel.LIST_SPAN)?.let { Device.record("copilot-list-debug", it) }
            Device.shot("copilot-chats")
            if (phone) Device.readShell("input keyevent 4")

            // A source chip opens the file in Files.
            compose.waitUntil(WAIT) { shown("copilot-source") }
            // The chips follow the answer, below the screen's end.
            compose.onNodeWithTag("copilot-turns").performScrollToNode(hasTestTag("copilot-source"))
            compose.onAllNodes(hasTestTag("copilot-source")).onFirst().performClick()
            compose.waitUntil(WAIT) { !shown("copilot-field") }
            Device.shot("copilot-source-opened")

            // Settings: Show steps.
            compose.goTo("nav:home")
            compose.until("account")
            compose.onNodeWithTag("account").performClick()
            compose.until("settings")
            compose.onNodeWithTag("settings").performScrollToNode(hasTestTag("copilot-steps:hidden"))
            compose.onNodeWithTag("copilot-steps:listed").performClick()
            compose.waitUntil(WAIT) {
                compose.onNodeWithTag("copilot-steps:listed").fetchSemanticsNode().config.getOrNull(SemanticsProperties.Selected) == true
            }
            Device.shot("copilot-settings-show-steps")
        }
    }
}
