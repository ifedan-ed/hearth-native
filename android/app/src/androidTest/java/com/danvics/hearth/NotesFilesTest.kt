package com.danvics.hearth

import android.graphics.Bitmap
import android.graphics.Color
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.toAllNotes
import com.danvics.hearth.Flows.until
import com.danvics.hearth.files.TestSeams
import org.junit.After
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * A photo and a drawing, each the first thing in a new note (the camera
 * stood in, TestSeams.takePhoto): the note takes it at once. With Hearth
 * out of reach the photo waits and comes into the note when Hearth is
 * back.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class NotesFilesTest {
    @get:Rule val compose = createEmptyComposeRule()

    @Before fun clean() {
        Device.signedOut()
        Device.resetStandin()
        TestSeams.takePhoto = { f ->
            val b = Bitmap.createBitmap(640, 480, Bitmap.Config.ARGB_8888).apply { eraseColor(Color.rgb(140, 190, 230)) }
            f.outputStream().use { b.compress(Bitmap.CompressFormat.JPEG, 90, it) }
            true
        }
    }

    @After fun back() {
        TestSeams.takePhoto = null
        Device.network(true)
    }

    /** How many nodes' tags start with [prefix]. */
    private fun count(prefix: String) = compose.onAllNodes(SemanticsMatcher("tag starts with $prefix") {
        it.config.getOrElseNullable(SemanticsProperties.TestTag) { null }?.startsWith(prefix) == true
    }).fetchSemanticsNodes().size

    /** New note: the round New button on phones, the list's on tablets. */
    private fun newNote() {
        val tag = if (compose.onAllNodes(hasTestTag("notes-new")).fetchSemanticsNodes().isNotEmpty()) "notes-new" else "plus"
        compose.until(tag)
        compose.onNodeWithTag(tag).performClick()
        compose.until("note-editor")
        // On a tablet the note before is beside the list until this one shows.
        compose.waitUntil(20_000) { count("picture:") + count("ink:") == 0 }
        compose.until("bar-attach")
    }

    private fun leave() {
        if (compose.onAllNodes(hasTestTag("note-back")).fetchSemanticsNodes().isNotEmpty()) compose.onNodeWithTag("note-back").performClick()
        compose.until("notes-list")
    }

    /** Still there once when the note is in step with Hearth. */
    private fun once(prefix: String) {
        val until = System.currentTimeMillis() + 3_000
        while (System.currentTimeMillis() < until) {
            compose.waitForIdle()
            check(count(prefix) == 1) { "$prefix shows ${count(prefix)} times" }
            Thread.sleep(100)
        }
    }

    private fun photo() {
        compose.onNodeWithTag("bar-attach").performClick()
        compose.until("attach-camera")
        compose.onNodeWithTag("attach-camera").performClick()
    }

    @Test
    fun aNewNoteTakesAPhotoAndADrawing() {
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
            compose.toAllNotes()
            newNote()
            photo()
            compose.waitUntil(20_000) { count("picture:") == 1 }
            once("picture:")
            Device.shot("note-new-photo")
            leave()
            newNote()
            compose.onNodeWithTag("bar-draw").performClick()
            compose.until("ink-canvas")
            compose.onNodeWithTag("ink-done").performClick()
            compose.waitUntil(20_000) { count("ink:") == 1 }
            once("ink:")
            Device.shot("note-new-drawing")
            leave()
            newNote()
            Device.network(false)
            photo()
            compose.waitUntil(20_000) { compose.onAllNodes(hasText("Added when connected")).fetchSemanticsNodes().isNotEmpty() }
            compose.waitForIdle()
            Device.shot("note-new-offline")
            check(count("picture:") == 0) { "the photo shows before Hearth has it" }
            Device.network(true)
            compose.waitUntil(90_000) { count("picture:") == 1 }
            Device.shot("note-new-back")
        }
    }
}
