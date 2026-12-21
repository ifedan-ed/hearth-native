package com.danvics.hearth

import android.content.ClipData
import android.content.ClipboardManager
import android.graphics.Rect
import android.os.SystemClock
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isFocused
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToIndex
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeDown
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.BySelector
import androidx.test.uiautomator.Direction
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.UiObject2
import androidx.test.uiautomator.Until
import com.danvics.hearth.Flows.WAIT
import com.danvics.hearth.Flows.toAllNotes
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.until
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Pasting into a note, signed in as demo against the stand-in (which
 * answers for Hearth's paste reader): Markdown pasted into a new note's
 * title becomes the title and the note's formatting (a heading, bold, a
 * nested list, a checklist, a table, code); formatted HTML keeps its
 * formatting; "Paste as plain text" from the field's menu pastes the
 * text as it is. The stand-in is then asked what the page holds, as the
 * web would read it. Every step is kept as a picture.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class NotesPasteTest {
    @get:Rule val compose = createEmptyComposeRule()

    @Before fun clean() {
        Device.signedOut()
        Device.resetStandin()
    }

    private fun tagStarts(prefix: String) = SemanticsMatcher("tag starts with $prefix") {
        it.config.getOrElseNullable(SemanticsProperties.TestTag) { null }?.startsWith(prefix) == true
    }

    /** The text of each line's field shown, in order. */
    private fun lineTexts(): List<String?> = compose.onAllNodes(tagStarts("field:")).fetchSemanticsNodes().map { n ->
        n.config.getOrElseNullable(SemanticsProperties.EditableText) { null }?.text
    }

    /** Whether the page holds a line with [words]: the page's list is
     *  scrolled to it, as only the lines on screen are drawn (a tablet's
     *  short landscape page under the keyboard shows two or three). */
    private fun onPage(words: String): Boolean = runCatching {
        compose.onNodeWithTag("note-lines").performScrollToNode(hasText(words, substring = true))
    }.isSuccess

    private fun waitFor(name: String, ok: () -> Boolean) {
        try {
            compose.waitUntil(WAIT) { ok() }
        } catch (e: androidx.compose.ui.test.ComposeTimeoutException) {
            Device.shot("failed-$name")
            throw AssertionError("$name: lines ${lineTexts()}", e)
        }
    }

    /** The object [selector] finds once it has stopped moving: the
     *  system's text menu and its overflow grow into place, and a tap
     *  taken from their first bounds can land beside the item. */
    private fun settled(screen: UiDevice, selector: BySelector, timeout: Long = 5_000): UiObject2? {
        var last: Rect? = null
        val end = SystemClock.uptimeMillis() + timeout
        while (SystemClock.uptimeMillis() < end) {
            val bounds = runCatching { screen.findObject(selector)?.visibleBounds }.getOrNull()
            if (bounds != null && bounds == last) return screen.findObject(selector)
            last = bounds
            SystemClock.sleep(200)
        }
        return null
    }

    /** Performs the accessibility click of the first clickable node
     *  holding [text] (or its nearest clickable ancestor) in any window,
     *  the system's floating text menu included. */
    private fun clickItem(text: String): Boolean {
        val automation = InstrumentationRegistry.getInstrumentation().uiAutomation
        for (window in automation.windows) {
            val root = window.root ?: continue
            for (node in root.findAccessibilityNodeInfosByText(text)) {
                if (node.text?.toString() != text) continue
                var target: android.view.accessibility.AccessibilityNodeInfo? = node
                while (target != null && !target.isClickable) target = target.parent
                if (target != null && target.performAction(android.view.accessibility.AccessibilityNodeInfo.ACTION_CLICK)) return true
            }
        }
        return false
    }

    /** Puts [text] (and [html], when given) on the clipboard, as copying
     *  it in another app would. */
    private fun copy(text: String, html: String? = null) {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val clip = if (html == null) ClipData.newPlainText("text", text) else ClipData.newHtmlText("text", text, html)
        InstrumentationRegistry.getInstrumentation().runOnMainSync {
            context.getSystemService(ClipboardManager::class.java).setPrimaryClip(clip)
        }
    }

    @Test
    fun markdownHtmlAndPlainPastes() {
        Device.launch().use { scenario ->
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
            compose.toAllNotes()
            val new = if (compose.onAllNodes(hasTestTag("notes-new")).fetchSemanticsNodes().isNotEmpty()) "notes-new" else "plus"
            waitFor("new-button") {
                if (compose.onAllNodes(hasTestTag(new)).fetchSemanticsNodes().size == 1) return@waitFor true
                runCatching { compose.onNodeWithTag("notes-rows").performTouchInput { swipeDown() } }
                false
            }
            compose.onNodeWithTag(new).performClick()
            compose.until("note-editor")
            compose.until("note-title")

            // A whole note of Markdown pasted into the new note's title.
            copy(MARKDOWN)
            compose.onNodeWithTag("note-title").performSemanticsAction(SemanticsActions.PasteText)
            // The caret ends after the table, at the note's end.
            waitFor("markdown") { onPage("Porto") }
            Device.shot("paste-markdown-end")
            compose.onNodeWithTag("note-lines").performScrollToIndex(0)
            compose.waitForIdle()
            assertEquals("Trip plan", compose.onNodeWithTag("note-title").fetchSemanticsNode().config[SemanticsProperties.EditableText].text)
            val shown = lineTexts()
            assertTrue("no Markdown signs left: $shown", shown.none { it != null && (it.startsWith("#") || it.startsWith("- ") || "**" in it) })
            assertTrue("the words: $shown", shown.contains("Packing") && shown.contains("Passport"))
            assertTrue("the checklist: $shown", compose.onAllNodes(tagStarts("task:")).fetchSemanticsNodes().isNotEmpty())
            Device.shot("paste-markdown")
            compose.onNodeWithTag("note-lines").performScrollToNode(hasTestTag("page-end"))
            compose.waitForIdle()

            // Formatted HTML at the end keeps its formatting.
            copy("Bold words and a link", "<p><b>Bold words</b> and <a href=\"https://example.org/x\">a link</a></p><ul><li>from the web</li></ul>")
            // A tap after the table puts the caret on an empty line at
            // the note's end. The last field in the semantics tree need
            // not be the last line on the page (the list keeps lines it
            // composed out of order), and a paste there went into the code.
            compose.onNodeWithTag("page-end").performClick()
            val end = tagStarts("field:") and isFocused()
            waitFor("end-line") {
                compose.onAllNodes(end).fetchSemanticsNodes().singleOrNull()
                    ?.config?.getOrElseNullable(SemanticsProperties.EditableText) { null }?.text?.isEmpty() == true
            }
            compose.onNode(end).performSemanticsAction(SemanticsActions.PasteText)
            // The editor moves the caret to the last pasted line itself.
            // A test scroll here can hide a line trapped behind the tools.
            fun lineVisible(tools: String): Boolean {
                var keyboard = false
                scenario.onActivity { activity ->
                    keyboard = androidx.core.view.ViewCompat.getRootWindowInsets(activity.window.decorView)
                        ?.isVisible(androidx.core.view.WindowInsetsCompat.Type.ime()) == true
                }
                if (!keyboard) return false
                val field = compose.onAllNodes(tagStarts("field:") and hasText("from the web"))
                    .fetchSemanticsNodes().singleOrNull() ?: return false
                val lines = compose.onNodeWithTag("note-lines").fetchSemanticsNode().boundsInRoot
                val panel = compose.onAllNodes(hasTestTag(tools)).fetchSemanticsNodes()
                    .singleOrNull()?.boundsInRoot ?: return false
                return field.config.getOrElseNullable(SemanticsProperties.Focused) { null } == true &&
                    panel.height > 0 && lines.bottom <= panel.top + 1f &&
                    field.size.height > 0 && field.positionInRoot.y >= lines.top - 1f &&
                    field.positionInRoot.y + field.size.height <= lines.bottom + 1f
            }
            waitFor("html") { lineVisible("format-bar") }
            Device.shot("paste-html")
            compose.onNodeWithTag("bar-format").performClick()
            compose.until("format-panel")
            waitFor("html-format") { lineVisible("format-panel") }
            Device.shot("paste-html-format")
            compose.onNodeWithTag("bar-format").performClick()
            waitFor("html-return") { lineVisible("format-bar") }

            // Paste as plain text, from the field's menu: the signs stay.
            copy("# not a heading\n- not an item")
            val screen = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
            check(screen.wait(Until.hasObject(By.text("from the web")), 5_000))
            val item = By.text("Paste as plain text")
            /** Opens the field's menu on a word of the line and taps
             *  Paste as plain text; whether the plain text arrived. */
            fun pastePlain(attempt: Int): Boolean {
                // The test clock owns Compose's pointer timeouts. Press
                // inside a word, even on a wide tablet field.
                val line = compose.onNode(tagStarts("field:") and hasText("from the web"))
                line.performTouchInput {
                    longClick(position = androidx.compose.ui.geometry.Offset(minOf(center.x, center.y), center.y))
                }
                compose.waitForIdle()
                val paste = settled(screen, By.text("Paste"))
                if (!screen.hasObject(item) && paste != null) {
                    // Use the overflow beside Paste, never the note's own
                    // menu. A short overflow list can itself need scrolling.
                    val row = paste.visibleBounds
                    val more = screen.findObjects(By.desc("More options")).firstOrNull {
                        it.visibleBounds.centerY() in row.top until row.bottom
                    } ?: throw AssertionError("No overflow beside Paste")
                    more.click()
                    if (!screen.wait(Until.hasObject(item), 3_000)) {
                        val overflow = By.scrollable(true).hasDescendant(By.text("Select all"))
                        screen.findObject(overflow)?.scroll(Direction.DOWN, 1f)
                    }
                }
                val plain = settled(screen, item)
                    ?: throw AssertionError("The menu does not offer Paste as plain text")
                Device.shot(if (attempt == 0) "paste-menu" else "paste-menu-again")
                // A tap at the item's centre was taken by the toolbar as
                // closing its overflow; the item's own click action goes
                // to the menu itself (the tap stays the fallback).
                if (!clickItem("Paste as plain text")) plain.click()
                return runCatching { compose.waitUntil(10_000) { onPage("# not a heading") && onPage("- not an item") } }.isSuccess
            }
            // The system's floating toolbar sometimes takes a tap on its
            // overflow item as closing the overflow (the tablet at large
            // text, 2026-12-21): the menu is back at its first row and
            // nothing was pasted. Once more, kept as a picture and in the
            // log, so a repeat shows in the results.
            if (!pastePlain(0)) {
                Device.shot("paste-plain-missed")
                android.util.Log.w("NotesPasteTest", "Paste as plain text: the first tap pasted nothing; trying once more")
                pastePlain(1)
            }
            waitFor("plain") { onPage("# not a heading") && onPage("- not an item") }
            Device.shot("paste-plain")

            // What Hearth holds, as the web would read the page.
            waitFor("saved") {
                val (_, found) = Device.web("GET", "/api/v1/notes/search?q=Trip")
                val id = Regex("\"id\":\"([^\"]+)\"").find(found)?.groupValues?.get(1) ?: return@waitFor false
                val (_, page) = Device.web("GET", "/api/v1/notes/pages/$id")
                listOf("\"heading\"", "\"taskList\"", "\"table\"", "\"codeBlock\"", "\"bold\"", "\"orderedList\"", "https://example.org/x", "# not a heading").all { it in page }
            }
        }
    }

    private companion object {
        /** A note as a chat answer or a Markdown file writes it. */
        val MARKDOWN = """
            # Trip plan

            Leave **early**; the tram is *slow* and the ~~bus~~ is gone.

            ## Packing

            - Passport
            - Clothes
              - Warm socks
            - [x] Tickets
            - [ ] Charger

            1. Book the room
            2. Tell the neighbours

            > Travel light.

            ```sh
            ls ~/tickets
            ```

            | City | Nights |
            | --- | --- |
            | Lisbon | 3 |
            | Porto | 2 |
        """.trimIndent()
    }
}
