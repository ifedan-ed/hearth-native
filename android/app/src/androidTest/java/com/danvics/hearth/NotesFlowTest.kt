package com.danvics.hearth

import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.ComposeTestRule
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.onLast
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToIndex
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeDown
import androidx.compose.ui.test.swipeRight
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.danvics.hearth.Flows.WAIT
import com.danvics.hearth.Flows.toAllNotes
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.until
import com.danvics.hearth.app.Timings
import com.danvics.hearth.notes.InkLatency
import com.danvics.hearth.notes.NotesModel
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Notes, native, signed in as demo against the stand-in's notes: the
 * list and its groups, the folders (a notebook made, a section renamed
 * and moved, the notebook deleted), a note's sheet, a checklist ticked, a
 * change made on the web arriving live, typing with Return in a list, a
 * new note with the format panel, a table and a drawing, search, a swipe
 * that pins. Every screen is kept (phone and tablet, light, dark, large
 * text) and the budgets recorded: the list from the device, a note
 * opened, a keystroke's frames, the ink's latency.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class NotesFlowTest {
    @get:Rule val compose = createEmptyComposeRule()

    @Before fun clean() {
        Device.signedOut()
        Device.resetStandin()
    }

    private fun tagStarts(prefix: String) = SemanticsMatcher("tag starts with $prefix") {
        it.config.getOrElseNullable(SemanticsProperties.TestTag) { null }?.startsWith(prefix) == true
    }

    /** The note row [title], scrolled to and waited for. */
    private fun ComposeTestRule.note(title: String) {
        waitUntil(WAIT) {
            if (onAllNodes(hasTestTag("note:$title")).fetchSemanticsNodes().isNotEmpty()) return@waitUntil true
            runCatching { onNodeWithTag("notes-rows").performScrollToNode(hasTestTag("note:$title")) }
            false
        }
    }

    @Test
    fun notesFromListToDrawing() {
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
            compose.toAllNotes()
            compose.note("Groceries")
            compose.waitForIdle()
            Device.shot("notes-list")
            Timings.last(NotesModel.LIST_SPAN)?.let { Device.record("notes-list-first-rows-debug", it) }

            // The folders: every note, the notebooks with their sections.
            if (compose.onAllNodes(hasTestTag("notes-folders")).fetchSemanticsNodes().isNotEmpty()) {
                compose.onNodeWithTag("notes-folders").performClick()
            }
            compose.until("folder:Meetings")
            Device.shot("notes-folders")
            folderChanges()
            compose.onNodeWithTag("folder:Meetings").performClick()
            compose.note("Team standup")
            Device.shot("notes-section")
            if (compose.onAllNodes(hasTestTag("notes-folders")).fetchSemanticsNodes().isNotEmpty()) {
                compose.onNodeWithTag("notes-folders").performClick()
            }
            compose.until("folder:all")
            compose.onNodeWithTag("folder:all").performClick()
            compose.note("Books to read")

            // A long press: the note's sheet.
            compose.onNodeWithTag("note:Books to read").performTouchInput { longClick() }
            compose.until("note-sheet")
            Device.shot("notes-sheet")
            Device.readShell("input keyevent 4")
            compose.waitUntil(WAIT) { compose.onAllNodes(hasTestTag("note-sheet")).fetchSemanticsNodes().isEmpty() }

            // A checklist opened; a box ticked.
            compose.note("Groceries")
            Timings.start(NotesModel.OPEN_SPAN)
            compose.onNodeWithTag("note:Groceries").performClick()
            compose.until("note-editor")
            waitFor("tasks") { compose.onAllNodes(tagStarts("task:")).fetchSemanticsNodes().size >= 4 }
            Timings.last(NotesModel.OPEN_SPAN)?.let { Device.record("notes-open-debug", it) }
            compose.onAllNodes(tagStarts("task:"))[1].performClick()
            Device.shot("note-checklist")

            // Someone types on the web: it arrives while the note is open.
            Device.web("POST", "/standin/notes/web-edit", """{"page":"p-groceries","append":"From the web"}""")
            waitFor("web-edit") { compose.onAllNodes(hasText("From the web")).fetchSemanticsNodes().isNotEmpty() }

            // Typing at the end of an item; Return makes the next item.
            compose.onAllNodes(tagStarts("field:"))[3].performClick()
            compose.onAllNodes(tagStarts("field:"))[3].performTextInput(" and tea")
            compose.onAllNodes(tagStarts("field:"))[3].performTextInput("\n")
            // The new, empty item comes after the line typed in (read in the
            // lines shown: the page may have scrolled the first ones away).
            waitFor("return-in-list") {
                val t = lineTexts()
                val i = t.indexOf("From the web")
                i > 0 && t[i - 1] == ""
            }
            compose.onNodeWithTag("note-lines").performScrollToNode(hasText("Coffee beans and tea"))
            typingFrames()
            Device.shot("note-typing")
            leaveNote()

            // A new note: its title, a heading from the format panel, a
            // checklist, a table.
            val beside = compose.onAllNodes(hasTestTag("notes-panes")).fetchSemanticsNodes().isNotEmpty()
            if (beside) {
                // Start below Today even when the first note was made today.
                compose.onNodeWithTag("notes-rows").performScrollToNode(hasTestTag("note:Recipes"))
                compose.onNodeWithTag("note:Recipes").assertIsDisplayed()
            }
            newNote()
            // The previous editor can still be beside the list while New runs.
            waitFor("blank-title") {
                compose.onAllNodes(hasTestTag("note-title")).fetchSemanticsNodes().singleOrNull()
                    ?.config?.getOrElseNullable(SemanticsProperties.EditableText) { null }?.text == ""
            }
            compose.onNodeWithTag("note-title").performTextInput("Packing")
            // New reveals the row. Do not scroll the list to find it here.
            if (beside) {
                waitFor("title-in-list") { compose.onAllNodes(hasTestTag("note:Packing")).fetchSemanticsNodes().isNotEmpty() }
                compose.onNodeWithTag("note:Packing").assertIsDisplayed()
            }
            compose.onNodeWithTag("note-title").performTextInput("\n")
            waitFor("first-line") { compose.onAllNodes(tagStarts("field:")).fetchSemanticsNodes().isNotEmpty() }
            compose.onAllNodes(tagStarts("field:")).onFirst().performTextInput("Documents")
            compose.onNodeWithTag("bar-format").performClick()
            compose.until("format-panel")
            compose.onNodeWithTag("style-heading").performClick()
            compose.onNodeWithTag("style-heading").assertIsSelected()
            // The first save gives the page a new id. Its row must stay in view.
            if (beside) compose.onNodeWithTag("note:Packing").assertIsDisplayed()
            Device.shot("note-format")
            compose.onNodeWithTag("bar-format").performClick()
            compose.onAllNodes(tagStarts("field:")).onFirst().performTextInput("\n")
            compose.onNodeWithTag("bar-checklist").performClick()
            compose.onAllNodes(tagStarts("field:")).onLast().performTextInput("Passport")
            compose.onAllNodes(tagStarts("field:")).onLast().performTextInput("\n")
            compose.onAllNodes(tagStarts("field:")).onLast().performTextInput("Charger")
            compose.onNodeWithTag("bar-table").performClick()
            waitFor("table") {
                if (compose.onAllNodes(tagStarts("cell:")).fetchSemanticsNodes().size == 4) return@waitFor true
                runCatching { compose.onNodeWithTag("note-lines").performScrollToNode(tagStarts("cell:")) }
                false
            }
            compose.onAllNodes(tagStarts("cell:"))[0].performTextInput("Bag")
            compose.onAllNodes(tagStarts("cell:"))[1].performTextInput("Small")
            compose.onAllNodes(tagStarts("cell:"))[1].performClick()
            Device.shot("note-new")

            // A drawing: strokes by finger, saved; the page shows it.
            InkLatency.samples.clear()
            compose.onNodeWithTag("bar-draw").performClick()
            compose.until("ink-canvas")
            compose.waitForIdle()
            // Strokes through the system's own input (real event times, so
            // the latency is the one a finger meets).
            val box = compose.onNodeWithTag("ink-canvas").fetchSemanticsNode().boundsInRoot
            fun stroke(x0: Float, y0: Float, x1: Float, y1: Float) {
                Device.readShell("input swipe ${(box.left + box.width * x0).toInt()} ${(box.top + box.height * y0).toInt()} ${(box.left + box.width * x1).toInt()} ${(box.top + box.height * y1).toInt()} 400")
            }
            for (k in 0 until 6) stroke(0.15f, 0.15f + 0.1f * k, 0.8f, 0.2f + 0.1f * k)
            compose.onNodeWithTag("ink-highlighter").performClick()
            stroke(0.1f, 0.3f, 0.9f, 0.3f)
            compose.waitForIdle()
            Device.shot("ink")
            val lat = synchronized(InkLatency.samples) { InkLatency.samples.sorted() }
            if (lat.isNotEmpty()) {
                Device.record("ink-latency-median-ms", lat[lat.size / 2])
                Device.record("ink-latency-max-ms", lat.last())
            }
            compose.onNodeWithTag("ink-done").performClick()
            waitFor("ink-block") {
                if (compose.onAllNodes(tagStarts("ink:")).fetchSemanticsNodes().isNotEmpty()) return@waitFor true
                runCatching { compose.onNodeWithTag("note-lines").performScrollToNode(tagStarts("ink:")) }
                false
            }
            Thread.sleep(2500)
            Device.shot("note-ink")
            leaveNote()

            // Search: the device's matches, then Hearth's.
            compose.onNodeWithTag("notes-search").performTextInput("tram")
            compose.note("Weekend in Lisbon")
            Device.shot("notes-search")
            compose.onNodeWithTag("notes-search").performTextClearance()
            Device.readShell("input keyevent 4")
            // A swipe to the end pins a note.
            compose.note("Books to read")
            compose.onNodeWithTag("swipe:Books to read").performTouchInput { swipeRight() }
            // Pinned heads the list (scrolled back to its top).
            waitFor("pinned") {
                if (compose.onAllNodes(hasTestTag("group:Pinned")).fetchSemanticsNodes().isNotEmpty()) return@waitFor true
                runCatching { compose.onNodeWithTag("notes-rows").performScrollToIndex(0) }
                false
            }
            Device.shot("notes-pinned")

            Device.screencap("notes")
        }
        // A Quick Note from outside (the intent the launcher's shortcuts and
        // the system's search send), as a cold start: Notes with a new note.
        val ctx = androidx.test.platform.app.InstrumentationRegistry.getInstrumentation().targetContext
        val quick = android.content.Intent(com.danvics.hearth.shortcuts.AppShortcuts.QUICK_NOTE)
            .setClass(ctx, com.danvics.hearth.app.MainActivity::class.java)
            .putExtra(com.danvics.hearth.app.LaunchOrigin.EXTRA, Device.origin)
        androidx.test.core.app.ActivityScenario.launch<com.danvics.hearth.app.MainActivity>(quick).use {
            compose.until("note-editor")
            compose.until("note-title")
            Device.shot("quick-note")
        }
    }

    /** The folders' row [tag], scrolled to and waited for. */
    private fun folder(tag: String) {
        compose.waitUntil(WAIT) {
            if (compose.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty()) return@waitUntil true
            runCatching { compose.onNodeWithTag("folders-rows").performScrollToNode(hasTestTag(tag)) }
            false
        }
    }

    /** The top of the folders' row [tag] on the screen. */
    private fun top(tag: String) = compose.onNodeWithTag(tag).fetchSemanticsNode().boundsInRoot.top

    /** Notebooks and sections changed from the folders, as the web
     *  changes them: a notebook made from the bar, a section renamed and
     *  moved to the top from its long press, the new notebook deleted
     *  after the question. */
    private fun folderChanges() {
        compose.onNodeWithTag("folders-new").performClick()
        compose.until("name-field")
        compose.onNodeWithTag("name-field").performTextInput("Garden")
        Device.shot("notes-folder-new")
        compose.onNodeWithTag("name-ok").performClick()
        folder("book:Garden")
        Device.shot("notes-folder-made")

        folder("folder:Travel")
        compose.onNodeWithTag("folder:Travel").performTouchInput { longClick() }
        compose.until("folder-sheet")
        Device.shot("notes-folder-sheet")
        compose.onNodeWithTag("folder-rename").performClick()
        compose.until("name-field")
        compose.onNodeWithTag("name-field").performTextClearance()
        compose.onNodeWithTag("name-field").performTextInput("Trips")
        compose.onNodeWithTag("name-ok").performClick()
        folder("folder:Trips")

        compose.onNodeWithTag("folder:Trips").performTouchInput { longClick() }
        compose.until("folder-move")
        compose.onNodeWithTag("folder-move").performClick()
        compose.until("folder-places")
        Device.shot("notes-folder-move")
        compose.onNodeWithTag("place:top").performClick()
        compose.waitUntil(WAIT) {
            compose.onAllNodes(hasTestTag("folder-places")).fetchSemanticsNodes().isEmpty() && top("folder:Trips") < top("folder:Notes")
        }

        folder("book:Garden")
        compose.onNodeWithTag("book:Garden").performTouchInput { longClick() }
        compose.until("folder-delete")
        compose.onNodeWithTag("folder-delete").performClick()
        compose.until("folder-delete-ok")
        Device.shot("notes-folder-delete")
        compose.onNodeWithTag("folder-delete-ok").performClick()
        compose.waitUntil(WAIT) { compose.onAllNodes(hasTestTag("book:Garden")).fetchSemanticsNodes().isEmpty() }
        Device.shot("notes-folders-after")
        folder("folder:Meetings")
    }

    /** Waits for [ok]; on a timeout the screen is kept as failed-[name]
     *  and the page's lines are named in the failure. */
    private fun waitFor(name: String, ok: () -> Boolean) {
        try {
            compose.waitUntil(WAIT) { ok() }
        } catch (e: androidx.compose.ui.test.ComposeTimeoutException) {
            Device.shot("failed-$name")
            throw AssertionError("$name: lines ${lineTexts()}", e)
        }
    }

    /** The text of each line's field shown, in order. */
    private fun lineTexts(): List<String?> = compose.onAllNodes(tagStarts("field:")).fetchSemanticsNodes().map { n ->
        n.config.getOrElseNullable(SemanticsProperties.EditableText) { null }?.text
    }

    /** New note: the round New button on phones, the list's on tablets. */
    private fun newNote() {
        val tag = if (compose.onAllNodes(hasTestTag("notes-new")).fetchSemanticsNodes().isNotEmpty()) "notes-new" else "plus"
        // The phones' New hides while a list scrolls on: a scroll back
        // brings it again, as a person's thumb would.
        waitFor("new-button") {
            if (compose.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().size == 1) return@waitFor true
            runCatching { compose.onNodeWithTag("notes-rows").performTouchInput { swipeDown() } }
            false
        }
        compose.onNodeWithTag(tag).performClick()
        compose.until("note-editor")
    }

    /** Back to the list (phones: the bar's back; tablets: the list is beside). */
    private fun leaveNote() {
        if (compose.onAllNodes(hasTestTag("note-back")).fetchSemanticsNodes().isNotEmpty()) {
            Device.readShell("input keyevent 4")
            compose.waitForIdle()
            if (compose.onAllNodes(hasTestTag("note-back")).fetchSemanticsNodes().isNotEmpty()) compose.onNodeWithTag("note-back").performClick()
        }
        compose.until("notes-list")
    }

    /**
     * Typing through the system's keyboard path (the shell's `input
     * text`, one key at a time), its frames read from the system's own
     * frame stats: the 90th percentile frame time while typing.
     */
    private fun typingFrames() {
        val pkg = androidx.test.platform.app.InstrumentationRegistry.getInstrumentation().targetContext.packageName
        Device.readShell("dumpsys gfxinfo $pkg reset")
        for (w in listOf("bread", "butter", "eggs", "honey", "jam")) {
            Device.readShell("input text $w")
            Device.readShell("input keyevent 62")
        }
        compose.waitForIdle()
        val stats = Device.readShell("dumpsys gfxinfo $pkg")
        Regex("90th percentile: (\\d+)ms").find(stats)?.groupValues?.get(1)?.toDoubleOrNull()?.let { Device.record("notes-typing-frame-p90-ms-debug", it) }
        Regex("Janky frames: (\\d+) \\(([\\d.]+)%\\)").find(stats)?.groupValues?.get(2)?.toDoubleOrNull()?.let { Device.record("notes-typing-janky-percent-debug", it) }
    }
}
