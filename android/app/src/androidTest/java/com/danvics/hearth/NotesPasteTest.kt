package com.danvics.hearth

import android.content.ClipData
import android.content.ClipboardManager
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onLast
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
import androidx.test.uiautomator.Direction
import androidx.test.uiautomator.UiDevice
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
        Device.launch().use {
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
            compose.onAllNodes(tagStarts("field:")).onLast().performClick()
            compose.onAllNodes(tagStarts("field:")).onLast().performSemanticsAction(SemanticsActions.PasteText)
            waitFor("html") { onPage("from the web") }
            Device.shot("paste-html")

            // Paste as plain text, from the field's menu: the signs stay.
            copy("# not a heading\n- not an item")
            // The field's menu is the system's floating bar: found on the
            // screen, behind its overflow when the bar is too narrow. The
            // touch is made twice at most: at the largest text the system's
            // clipboard preview, just shown for the copy, took the first one
            // (EAS, phone-large).
            val screen = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
            val item = By.text("Paste as plain text")
            for (attempt in 1..2) {
                compose.onAllNodes(tagStarts("field:")).onLast().performTouchInput { longClick() }
                if (!screen.wait(Until.hasObject(item), 5_000)) screen.findObject(By.desc("More options"))?.click()
                // The overflow's list scrolls at the largest text.
                if (!screen.wait(Until.hasObject(item), 3_000)) screen.findObject(By.scrollable(true))?.scroll(Direction.DOWN, 1f)
                if (screen.wait(Until.hasObject(item), 3_000)) break
                Device.shot("paste-menu-try-$attempt")
            }
            assertTrue("the menu offers Paste as plain text", screen.hasObject(item))
            Device.shot("paste-menu")
            screen.findObject(item).click()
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
