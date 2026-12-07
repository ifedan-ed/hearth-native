package com.danvics.hearth

import android.content.ClipboardManager
import androidx.compose.ui.geometry.Offset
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
            val first = onScreen(heading, layoutOf(heading).getBoundingBox(1).center)
            run {
                // Diagnosis: the rule's own long click, then what holds the focus,
                // whether a menu came, and whether the copy key copies.
                val local = layoutOf(heading).getBoundingBox(1).center
                compose.onNode(heading).performTouchInput { longClick(local) }
                Thread.sleep(2000)
                Device.shot("debug-rule-press")
                val focused = compose.onAllNodes(androidx.compose.ui.test.isFocused(), useUnmergedTree = true).fetchSemanticsNodes()
                    .map { it.config.toString().take(160) }
                val menu = UiDevice.getInstance(instrumentation).findObject(By.text(Pattern.compile("(?i)copy"))) != null
                val cm = instrumentation.targetContext.getSystemService(ClipboardManager::class.java)
                Device.readShell("input keyevent 278")
                Thread.sleep(1000)
                var clip = ""
                instrumentation.runOnMainSync { clip = cm.primaryClip?.getItemAt(0)?.text?.toString().orEmpty() }
                Device.record("debug-menu-${if (menu) 1 else 0}-clip-${clip.length}-focused-${focused.size}", 0.0)
                java.io.File(checkNotNull(instrumentation.targetContext.getExternalFilesDir("shots")), "debug-focus.txt")
                    .writeText("menu=$menu clip=$clip\n" + focused.joinToString("\n"))
            }
            val word = copy { finger(first, first) }
            check(word == "Harbour") { "the long press copied \"$word\"" }

            // A press and a drag: from the paragraph's first word to the
            // first word of its second line.
            val para = hasText("Harbour Lights is a story", substring = true)
            compose.onNodeWithTag("copilot-turns").performScrollToNode(para)
            val layout = layoutOf(para)
            check(layout.lineCount >= 2) { "the paragraph is on one line" }
            val words = layout.layoutInput.text.text
            val from = onScreen(para, layout.getBoundingBox(1).center)
            val to = onScreen(para, layout.getBoundingBox(layout.getLineStart(1) + 1).center)
            val dragged = copy {
                finger(from, to)
                Device.shot("copilot-select-drag")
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

    /** [at], a place in the text [matcher] finds, on the screen. */
    private fun onScreen(matcher: SemanticsMatcher, at: Offset): Offset =
        compose.onNode(matcher).fetchSemanticsNode().positionOnScreen + at

    /**
     * A finger through the device's own input command, as a person's:
     * held still at [from] past a long press, then (when [to] is
     * elsewhere) dragged there; lifted. (The Compose rule's touch input
     * selected the words but the system's text menu came up only now and
     * then after it; events made in the test's process selected nothing.)
     */
    private fun finger(from: Offset, to: Offset) {
        val (x1, y1, x2, y2) = listOf(from.x, from.y, to.x, to.y).map { it.toInt() }
        if (from == to) {
            Device.readShell("input touchscreen swipe $x1 $y1 $x1 $y1 1200")
            Device.shot("debug-after-press")
        } else {
            Device.readShell("input touchscreen draganddrop $x1 $y1 $x2 $y2 1500")
        }
        compose.waitForIdle()
    }

    /** The text's layout as drawn, for the places of its characters. */
    private fun layoutOf(matcher: SemanticsMatcher): TextLayoutResult {
        val out = mutableListOf<TextLayoutResult>()
        compose.onNode(matcher).fetchSemanticsNode().config[SemanticsActions.GetTextLayoutResult].action?.invoke(out)
        return out.single()
    }

    /** Makes a selection with [select], taps the system menu's Copy, and
     *  answers what the clipboard then holds. */
    private fun copy(select: () -> Unit): String {
        val clipboard = instrumentation.targetContext.getSystemService(ClipboardManager::class.java)
        instrumentation.runOnMainSync { clipboard.clearPrimaryClip() }
        select()
        val device = UiDevice.getInstance(instrumentation)
        val item = device.wait(Until.findObject(By.text(Pattern.compile("(?i)copy"))), WAIT)
        if (item == null) {
            Device.shot("failed-copy-menu")
            val dir = checkNotNull(instrumentation.targetContext.getExternalFilesDir("shots"))
            java.io.File(dir, "failed-copy-menu-windows.xml").outputStream().use { device.dumpWindowHierarchy(it) }
        }
        checkNotNull(item) { "no Copy in the selection's menu" }.click()
        var text = ""
        compose.waitUntil(WAIT) {
            instrumentation.runOnMainSync { text = clipboard.primaryClip?.getItemAt(0)?.text?.toString().orEmpty() }
            text.isNotEmpty()
        }
        return text
    }
}
