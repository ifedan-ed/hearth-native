package com.danvics.hearth

import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeDown
import androidx.compose.ui.test.swipeLeft
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.danvics.hearth.Flows.WAIT
import com.danvics.hearth.Flows.goTo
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
 * Notes' list against Hearth, signed in as demo on the stand-in (which
 * counts its API calls): idle, the lists are not asked for again; a note
 * made in a folder is in that folder at once and on Hearth; a note
 * deleted by the swipe and one deleted from its sheet are gone from the
 * list and from Hearth.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class NotesFolderTest {
    @get:Rule val compose = createEmptyComposeRule()

    @Before fun clean() {
        Device.signedOut()
        Device.resetStandin()
    }

    private fun waitFor(name: String, ok: () -> Boolean) {
        try {
            compose.waitUntil(WAIT) { ok() }
        } catch (e: androidx.compose.ui.test.ComposeTimeoutException) {
            Device.shot("failed-$name")
            throw AssertionError(name, e)
        }
    }

    private fun shown(tag: String) = compose.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty()

    /** The note row [title], scrolled to and waited for. */
    private fun note(title: String) = waitFor("note $title") {
        if (shown("note:$title")) return@waitFor true
        runCatching { compose.onNodeWithTag("notes-rows").performScrollToNode(hasTestTag("note:$title")) }
        false
    }

    /** How many times the stand-in was asked a call starting with [call]. */
    private fun asked(call: String): Int {
        val (_, body) = Device.web("GET", "/standin/asked?call=" + java.net.URLEncoder.encode(call, "UTF-8"))
        return Regex("\"count\":(\\d+)").find(body)?.groupValues?.get(1)?.toInt() ?: -1
    }

    /** Whether Hearth has a page titled [title]. */
    private fun onHearth(title: String): Boolean =
        Device.web("GET", "/api/v1/notes/search?q=" + java.net.URLEncoder.encode(title, "UTF-8")).second.contains("\"title\":\"$title\"")

    /**
     * Phones, as Apple Notes: Notes opens on its folders; a folder pushes
     * its list (the up arrow back); a note over the list; the system's back
     * steps back one level each. Tablets show the panes and skip it.
     */
    @Test
    fun foldersFirstOnPhones() {
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
            compose.goTo("nav:notes")
            waitFor("notes") { shown("notes-folders-list") || shown("notes-panes") }
            if (shown("notes-panes")) return@use
            assertTrue("Notes opened on a list, not the folders", !shown("notes-list"))
            Device.shot("notes-nav-folders")
            compose.onNodeWithTag("folder:Travel").performClick()
            compose.until("notes-list")
            note("Weekend in Lisbon")
            assertTrue("the list has no way back to the folders", shown("notes-folders"))
            Device.shot("notes-nav-folder")
            compose.onNodeWithTag("notes-folders").performClick()
            compose.until("notes-folders-list")
            compose.onNodeWithTag("folder:Travel").performClick()
            note("Weekend in Lisbon")
            compose.onNodeWithTag("note:Weekend in Lisbon").performClick()
            compose.until("note-editor")
            Device.shot("notes-nav-note")
            // The system's back: the note, then the list.
            Device.readShell("input keyevent 4")
            compose.waitForIdle()
            if (shown("note-editor")) Device.readShell("input keyevent 4")
            compose.until("notes-list")
            Device.readShell("input keyevent 4")
            compose.until("notes-folders-list")
            Device.shot("notes-nav-back")
        }
    }

    @Test
    fun aNoteMadeInAFolderAndDeleted() {
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
            compose.toAllNotes()
            note("Groceries")
            // Idle: the lists are not asked for again.
            Thread.sleep(3_000)
            val listed = asked("GET /api/v1/notes/sections")
            assertTrue("the lists were read once", listed > 0)
            Thread.sleep(12_000)
            assertEquals("the lists were asked for again while idle", listed, asked("GET /api/v1/notes/sections"))

            // A folder, and a new note in it.
            if (shown("notes-folders")) compose.onNodeWithTag("notes-folders").performClick()
            compose.until("folder:Travel")
            compose.onNodeWithTag("folder:Travel").performClick()
            note("Weekend in Lisbon")
            assertEquals("opening a folder asked for every list again", listed, asked("GET /api/v1/notes/sections"))
            val new = if (shown("notes-new")) "notes-new" else "plus"
            waitFor("new-button") {
                if (compose.onAllNodes(hasTestTag(new)).fetchSemanticsNodes().size == 1) return@waitFor true
                runCatching { compose.onNodeWithTag("notes-rows").performTouchInput { swipeDown() } }
                false
            }
            compose.onNodeWithTag(new).performClick()
            compose.until("note-editor")
            compose.until("note-title")
            compose.onNodeWithTag("note-title").performTextInput("Train times")
            if (shown("note-back")) {
                Device.readShell("input keyevent 4")
                compose.waitForIdle()
                if (shown("note-back")) compose.onNodeWithTag("note-back").performClick()
            }
            compose.until("notes-list")
            note("Train times")
            Device.shot("notes-folder-new")
            waitFor("on Hearth, in Travel") { Device.web("GET", "/api/v1/notes/sections/4102/pages").second.contains("Train times") }

            // Deleted by the swipe.
            compose.onNodeWithTag("swipe:Train times").performTouchInput { swipeLeft() }
            waitFor("gone from the list") { !shown("note:Train times") }
            waitFor("gone from Hearth") { !onHearth("Train times") }
            Device.shot("notes-folder-deleted")

            // Deleted from its sheet.
            compose.onNodeWithTag("note:Weekend in Lisbon").performTouchInput { longClick() }
            compose.until("note-delete")
            compose.onNodeWithTag("note-delete").performClick()
            waitFor("sheet's delete: gone from the list") { !shown("note:Weekend in Lisbon") }
            waitFor("sheet's delete: gone from Hearth") { !onHearth("Weekend in Lisbon") }
            Device.shot("notes-folder-deleted-sheet")
        }
    }
}
