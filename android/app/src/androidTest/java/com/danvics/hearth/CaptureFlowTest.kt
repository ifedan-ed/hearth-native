package com.danvics.hearth

import android.Manifest
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Color
import android.net.Uri
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.ComposeTestRule
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeRight
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.Flows.WAIT
import com.danvics.hearth.Flows.files
import com.danvics.hearth.Flows.goTo
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.until
import com.danvics.hearth.core.NoteScopeArg
import com.danvics.hearth.files.TestSeams
import com.danvics.hearth.notes.CaptureActivity
import java.io.File
import org.junit.After
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Quick capture, signed in as demo against the stand-in: New's Quick
 * capture with words and a picture (a stand-in for the photo picker),
 * offline, landing in Notes at once; a voice note recorded; a link whose
 * page gives the note its title; the share sheet's capture over another
 * app; and a capture filed out of Quick Notes with one swipe.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class CaptureFlowTest {
    @get:Rule val compose = createEmptyComposeRule()

    private val context get() = InstrumentationRegistry.getInstrumentation().targetContext

    @Before fun clean() {
        Device.signedOut()
        Device.resetStandin()
        InstrumentationRegistry.getInstrumentation().uiAutomation
            .grantRuntimePermission(context.packageName, Manifest.permission.RECORD_AUDIO)
    }

    @After fun seams() {
        TestSeams.pickPictures = null
        Device.network(true)
        Device.resetStandin()
    }

    /** A photo as the picker hands it: a small JPEG in the app's cache. */
    private fun photo(): List<Uri> {
        val dir = File(context.cacheDir, "capture-test").apply { mkdirs() }
        val f = File(dir, "Hall cupboard.jpg")
        val b = Bitmap.createBitmap(320, 240, Bitmap.Config.ARGB_8888).apply { eraseColor(Color.rgb(196, 140, 90)) }
        f.outputStream().use { b.compress(Bitmap.CompressFormat.JPEG, 85, it) }
        return listOf(Uri.fromFile(f))
    }

    /** New (the round button on phones, Files' own on tablets) and its
     *  Quick capture. */
    private fun ComposeTestRule.openCapture() {
        files()
        waitUntil(WAIT) { listOf("new", "plus").any { onAllNodes(hasTestTag(it), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() } }
        val tag = if (onAllNodes(hasTestTag("new"), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()) "new" else "plus"
        onNodeWithTag(tag, useUnmergedTree = true).performClick()
        until("new-capture")
        onNodeWithTag("new-capture").performClick()
        until("capture-sheet")
    }

    /** The note [title] in the list shown, waited for (scrolled to). */
    private fun ComposeTestRule.note(title: String, wait: Long = WAIT) {
        waitUntil(wait) {
            if (onAllNodes(hasTestTag("note:$title")).fetchSemanticsNodes().isNotEmpty()) return@waitUntil true
            runCatching { onNodeWithTag("notes-rows").performScrollToNode(hasTestTag("note:$title")) }
            false
        }
    }

    private fun ComposeTestRule.allNotes() {
        goTo("nav:notes")
        until("notes-list")
        if (onAllNodes(hasTestTag("folder:all")).fetchSemanticsNodes().isEmpty() &&
            onAllNodes(hasTestTag("notes-folders")).fetchSemanticsNodes().isNotEmpty()
        ) {
            onNodeWithTag("notes-folders").performClick()
        }
        if (onAllNodes(hasTestTag("folder:all")).fetchSemanticsNodes().isNotEmpty()) {
            onNodeWithTag("folder:all").performClick()
        }
    }

    @Test
    fun capturesLandInQuickNotes() {
        TestSeams.pickPictures = ::photo
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")

            // Words and a picture, offline: the note is there at once.
            Device.network(false)
            compose.openCapture()
            Device.shot("capture-sheet")
            compose.onNodeWithTag("capture-text").performTextInput("Measure the hall cupboard\nWidth and depth")
            compose.onNodeWithTag("capture-photos").performClick()
            compose.until("capture-picture")
            compose.waitForIdle()
            Device.shot("capture-filled")
            compose.onNodeWithTag("capture-save").performClick()
            compose.allNotes()
            compose.note("Measure the hall cupboard")
            Device.shot("capture-offline-listed")
            Device.network(true)

            // A voice note.
            compose.openCapture()
            compose.onNodeWithTag("capture-record").performClick()
            compose.until("capture-timer")
            Thread.sleep(1500)
            Device.shot("capture-recording")
            compose.onNodeWithTag("capture-stop").performClick()
            compose.until("capture-voice-remove")
            Device.shot("capture-voice")
            compose.onNodeWithTag("capture-save").performClick()

            // A link: its page's title becomes the note's.
            compose.openCapture()
            compose.onNodeWithTag("capture-text").performTextInput("${Device.origin}/standin/link")
            compose.onNodeWithTag("capture-save").performClick()
            compose.allNotes()
            compose.note("Autumn walk in the hills", wait = 30_000)
            compose.waitUntil(WAIT) {
                val rows = Device.services().hearth.notesList(NoteScopeArg.All, 100u, 0u, System.currentTimeMillis(), 0)
                rows.any { it.title.startsWith("Voice note ") && !it.id.startsWith("local-") }
            }
            Device.shot("capture-listed")

            // Filed out of Quick Notes with one swipe.
            if (compose.onAllNodes(hasTestTag("notes-folders")).fetchSemanticsNodes().isNotEmpty()) {
                compose.onNodeWithTag("notes-folders").performClick()
            }
            compose.until("folder:Quick Notes")
            Device.shot("capture-folders")
            compose.onNodeWithTag("folder:Quick Notes").performClick()
            compose.note("Measure the hall cupboard")
            Device.shot("capture-inbox")
            compose.onNodeWithTag("swipe:Measure the hall cupboard").performTouchInput { swipeRight() }
            compose.until("move-sheet")
            Device.shot("capture-file")
            compose.onNodeWithTag("move-to:Meetings").performClick()
            compose.waitUntil(WAIT) { compose.onAllNodes(hasTestTag("note:Measure the hall cupboard")).fetchSemanticsNodes().isEmpty() }
            val meetings = Device.services().hearth.notesList(NoteScopeArg.Section(4103), 100u, 0u, System.currentTimeMillis(), 0)
            assertTrue(meetings.any { it.title == "Measure the hall cupboard" })
        }
    }

    @Test
    fun theShareSheetCapturesIntoNotes() {
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
        }
        val share = Intent(context, CaptureActivity::class.java)
            .setAction(Intent.ACTION_SEND)
            .setType("text/plain")
            .putExtra(Intent.EXTRA_SUBJECT, "Bread recipe")
            // A typed title stays; the link's page gives only its picture.
            .putExtra(Intent.EXTRA_TEXT, "${Device.origin}/standin/link")
        ActivityScenario.launch<CaptureActivity>(share).use {
            compose.until("capture-sheet")
            compose.waitForIdle()
            Device.shot("capture-share")
            compose.onNodeWithTag("capture-save").performClick()
        }
        compose.waitUntil(30_000) {
            Device.services().hearth.notesList(NoteScopeArg.All, 200u, 0u, System.currentTimeMillis(), 0)
                .any { it.title == "Bread recipe" && !it.id.startsWith("local-") }
        }
    }
}
