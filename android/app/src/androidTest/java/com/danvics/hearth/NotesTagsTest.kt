package com.danvics.hearth

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.performTouchInput
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.danvics.hearth.Flows.WAIT
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.toAllNotes
import com.danvics.hearth.Flows.until
import org.junit.After
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Tags on the stand-in: an open note's under its title, put on, taken off
 * (one of them with no network, sent when it is back), one tapped for its
 * pages; every tag with its count, one renamed on every page.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class NotesTagsTest {
    @get:Rule val compose = createEmptyComposeRule()

    @Before fun clean() {
        Device.signedOut()
        Device.resetStandin()
    }

    @After fun online() = Device.network(true)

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

    /** Hearth's page Recipes, as JSON. */
    private fun onHearth() = Device.web("GET", "/api/v1/notes/pages/p-recipes").second

    @Test
    fun tagsArePutOnTakenOffOpenedAndRenamed() {
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
            compose.toAllNotes()
            note("Recipes")
            compose.onNodeWithTag("note:Recipes").performClick()
            compose.until("note-tag:food")
            compose.until("note-tag:home")
            Device.shot("tags-note")

            compose.onNodeWithTag("note-tag-add").performClick()
            compose.until("tag-offer:travel/lisbon")
            Device.shot("tags-add")
            compose.onNodeWithTag("tag-field").performTextInput("autumn")
            compose.onNodeWithTag("tag-ok").performClick()
            compose.until("note-tag:autumn")
            waitFor("autumn on Hearth") { onHearth().contains("\"autumn\"") }

            // Taken off with no network: gone here, sent when it is back.
            Device.network(false)
            compose.onNodeWithTag("note-tag-remove:autumn").performClick()
            waitFor("autumn gone") { !shown("note-tag:autumn") }
            Device.shot("tags-offline")
            Device.network(true)
            waitFor("autumn gone from Hearth") { !onHearth().contains("\"autumn\"") }

            // Its pages: this note and the other one tagged so.
            compose.onNodeWithTag("note-tag:home").performClick()
            compose.until("notes-list")
            note("Gift ideas")
            note("Recipes")
            Device.shot("tags-pages")

            // On a phone back is the note, then its list.
            if (!shown("notes-panes")) {
                compose.onNodeWithTag("notes-folders").performClick()
                compose.until("note-tag:home")
                compose.onNodeWithTag("note-back").performClick()
                compose.until("notes-list")
            }
            if (shown("notes-folders")) compose.onNodeWithTag("notes-folders").performClick()
            compose.until("folder:tags")
            compose.onNodeWithTag("folder:tags").performClick()
            compose.until("tag:home")
            Device.shot("tags-all")

            compose.onNodeWithTag("tag:home").performTouchInput { longClick() }
            compose.until("tag-rename")
            compose.onNodeWithTag("tag-rename").performClick()
            compose.until("tag-field")
            compose.onNodeWithTag("tag-field").performTextReplacement("food")
            compose.onNodeWithTag("tag-pages").performScrollTo().assertTextContains("On 2 pages. #food is already on 1 page: they become one tag")
            Device.shot("tags-rename")
            compose.onNodeWithTag("tag-field").performTextReplacement("house")
            compose.onNodeWithTag("tag-ok").performClick()
            compose.until("tag:house")
            waitFor("renamed on Hearth") { onHearth().contains("\"house\"") && !onHearth().contains("\"home\"") }
            Device.shot("tags-renamed")
        }
    }
}
