package com.danvics.hearth

import android.app.UiAutomation
import android.content.ClipboardManager
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.swipeDown
import androidx.compose.ui.test.swipeUp
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.text.TextLayoutResult
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import com.danvics.hearth.Flows.WAIT
import com.danvics.hearth.Flows.goTo
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.row
import com.danvics.hearth.Flows.until
import com.danvics.hearth.app.Timings
import com.danvics.hearth.copilot.CopilotModel
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import java.util.regex.Pattern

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

    /**
     * A finished answer selected in place, on the stand-in's long answer
     * (core/crates/copilot/tests/fixtures/long-answer.md): a long press
     * selects a word, a press and a drag select from it across lines, and
     * the system's Copy puts exactly that on the clipboard. A link in the
     * answer opens its folder. A longer chat is then scrolled through and
     * back, its janky frames recorded.
     */
    @Test
    fun selectCopyAndOpenALink() {
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
            Device.web("POST", "/standin/copilot", """{"delay_ms":5}""")
            compose.until("copilot")
            compose.onNodeWithTag("copilot").performClick()
            ask("Write a long note")

            // A long press on the heading's first word: that word.
            val heading = hasText("Harbour Lights")
            compose.onNodeWithTag("copilot-turns").performScrollToNode(heading)
            Device.shot("copilot-select-answer")
            val first = layoutOf(heading).getBoundingBox(1).center
            val word = copy("copilot-select-word") { compose.onNode(heading).performTouchInput { longClick(first) } }
            check(word == "Harbour") { "the long press copied \"$word\"" }

            // A press and a drag: from the paragraph's first word to the
            // first word of its second line.
            val para = hasText("Harbour Lights is a story", substring = true)
            compose.onNodeWithTag("copilot-turns").performScrollToNode(para)
            val layout = layoutOf(para)
            check(layout.lineCount >= 2) { "the paragraph is on one line" }
            val words = layout.layoutInput.text.text
            val from = layout.getBoundingBox(1).center
            val to = layout.getBoundingBox(layout.getLineStart(1) + 1).center
            val dragged = copy("copilot-select-drag") {
                compose.onNode(para).performTouchInput {
                    down(from)
                    advanceEventTime(viewConfiguration.longPressTimeoutMillis + 300)
                    for (i in 1..10) moveTo(from + (to - from) * (i / 10f))
                    up()
                }
            }
            check(dragged.length > layout.getLineStart(1) && words.startsWith(dragged)) {
                "the drag copied \"$dragged\", not the paragraph's start to its second line"
            }

            // A link opens its folder in Files.
            val link = hasText("Documents folder", substring = true)
            compose.onNodeWithTag("copilot-turns").performScrollToNode(link)
            val item = layoutOf(link)
            val at = item.layoutInput.text.text.indexOf("Documents folder")
            val target = item.getBoundingBox(at + 3).center
            compose.onNode(link).performTouchInput { click(target) }
            compose.waitUntil(WAIT) { !shown("copilot-field") }
            compose.row("Contract.pdf")
            Device.shot("copilot-select-link-opened")

            // A longer chat: two more answers, then scrolled through and back.
            compose.until("copilot")
            compose.onNodeWithTag("copilot").performClick()
            ask("Write a long note again")
            ask("One more long note")
            val app = instrumentation.targetContext.packageName
            Device.readShell("dumpsys gfxinfo $app reset")
            repeat(3) {
                compose.onNodeWithTag("copilot-turns").performTouchInput { swipeDown(durationMillis = 250) }
                compose.onNodeWithTag("copilot-turns").performTouchInput { swipeUp(durationMillis = 250) }
            }
            compose.waitForIdle()
            val janky = Regex("""Janky frames: \d+ \(([\d.]+)%\)""").find(Device.readShell("dumpsys gfxinfo $app"))
            janky?.let { Device.record("copilot-scroll-janky-percent-debug", it.groupValues[1].toDouble()) }
            Device.shot("copilot-select-scrolled")
            Device.web("POST", "/standin/copilot", """{"delay_ms":25}""")
        }
    }

    private val instrumentation get() = InstrumentationRegistry.getInstrumentation()
    private var lastCopied = ""

    /** Asks [question] in the chat open and waits for the answer to end. */
    private fun ask(question: String) {
        compose.until("copilot-field")
        compose.onNodeWithTag("copilot-field").performTextInput(question)
        compose.waitUntil(WAIT) {
            compose.onNodeWithTag("copilot-send").fetchSemanticsNode().config.getOrNull(SemanticsProperties.Disabled) == null
        }
        compose.onNodeWithTag("copilot-send").performClick()
        compose.waitUntil(60_000) { !shown("copilot-stop") && shown("copilot-send") }
    }

    /** The text's layout as drawn, for the places of its characters. */
    private fun layoutOf(matcher: SemanticsMatcher): TextLayoutResult {
        val out = mutableListOf<TextLayoutResult>()
        compose.onNode(matcher).fetchSemanticsNode().config[SemanticsActions.GetTextLayoutResult].action?.invoke(out)
        return out.single()
    }

    /** Makes a selection with [select] (its screen kept as [shot]), taps
     *  the system menu's Copy, and answers what the clipboard then holds
     *  (which differs from what the last copy put there). */
    private fun copy(shot: String, select: () -> Unit): String {
        val clipboard = instrumentation.targetContext.getSystemService(ClipboardManager::class.java)
        fun clip(): String {
            var text = ""
            instrumentation.runOnMainSync { text = clipboard.primaryClip?.getItemAt(0)?.text?.toString().orEmpty() }
            return text
        }
        // The window in touch mode, as a finger leaves it: the rule's
        // touches go to the views directly and leave the mode as the
        // flow's taps through semantics left it (off), and Compose gives a
        // selection made out of touch mode no handles and no menu.
        instrumentation.setInTouchMode(true)
        select()
        // The selection with its handles and menu, settled: they come a
        // moment after the finger lifts (a screen taken at once showed
        // neither, and the menu was never found; two seconds on, it was).
        Thread.sleep(2000)
        Device.shot(shot)
        // UI Automator reads the system's windows only now: connected
        // before the gesture (its accessibility settings in force), the
        // selection came without its handles and menu.
        val menu = UiDevice.getInstance(instrumentation)
        val item = menu.wait(Until.findObject(By.text(Pattern.compile("(?i)copy"))), WAIT)
        if (item == null) Device.shot("failed-copy-menu")
        checkNotNull(item) { "no Copy in the selection's menu" }.click()
        var text = ""
        compose.waitUntil(WAIT) {
            text = clip()
            text.isNotEmpty() && text != lastCopied
        }
        lastCopied = text
        // The system's copied-text preview goes before the next step: a
        // new selection's menu does not come while it is up.
        menu.wait(Until.gone(By.res(Pattern.compile("com.android.systemui:id/clipboard.*"))), 15_000)
        // And let go of those settings again for the next gesture.
        instrumentation.getUiAutomation(UiAutomation.FLAG_DONT_SUPPRESS_ACCESSIBILITY_SERVICES)
        instrumentation.getUiAutomation()
        return text
    }
}
