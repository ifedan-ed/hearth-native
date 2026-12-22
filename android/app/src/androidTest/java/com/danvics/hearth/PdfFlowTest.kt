package com.danvics.hearth

import android.content.Intent
import android.net.Uri
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.test.assertIsOff
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextInputSelection
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipe
import androidx.compose.ui.text.TextRange
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.danvics.hearth.Flows.WAIT
import com.danvics.hearth.Flows.files
import com.danvics.hearth.Flows.openRow
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.row
import com.danvics.hearth.Flows.until
import com.danvics.hearth.app.LaunchOrigin
import com.danvics.hearth.app.MainActivity
import com.danvics.hearth.app.Timings
import com.danvics.hearth.pdf.FIRST_PAGE
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The PDF screen on a device against the stand-in: a PDF opened from
 * Files, its pages, the contents, the pages sheet and a search; then a
 * pen stroke, a shape and undo; a form field filled; a signature drawn,
 * placed and signed; and once back in Files the stand-in reads, as the
 * web would, the comments, the value and the signing the app made. The
 * screens are kept (light, dark, large text) and the first page's time
 * recorded.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class PdfFlowTest {
    @get:Rule val compose = createEmptyComposeRule()

    @Before fun clean() {
        Device.signedOut()
        Device.resetStandin()
    }

    /** Exercise both hardware deletion keys in the focused native input.
     *  Delete the last character and one from the middle. */
    private fun correctText(tag: String) {
        val field = compose.onNodeWithTag(tag)
        field.performClick()
        field.performTextClearance()
        field.performTextInput("Adxaq")
        field.assertTextEquals("Adxaq")
        val keys = androidx.test.platform.app.InstrumentationRegistry.getInstrumentation()
        fun press(key: Int, expected: String) {
            keys.sendKeyDownUpSync(key)
            // Hardware input can arrive on the next frame.
            compose.waitUntil(WAIT) {
                field.fetchSemanticsNode().config[SemanticsProperties.EditableText].text == expected
            }
            field.assertTextEquals(expected)
        }
        press(android.view.KeyEvent.KEYCODE_DEL, "Adxa")
        // A D-pad event can move focus in the keyboard instead of
        // moving the caret. Put it immediately before the extra x.
        field.performTextInputSelection(TextRange(2))
        assertEquals(TextRange(2), field.fetchSemanticsNode().config[SemanticsProperties.TextSelectionRange])
        press(android.view.KeyEvent.KEYCODE_FORWARD_DEL, "Ada")
    }

    /** A shared link opened while a PDF is being filled in: the link's page
     *  shows at once, and the words typed so far have reached Hearth. */
    @Test
    fun aSharedLinkSavesThePdfAndOpens() {
        Device.withNewIntents { scenario ->
            compose.password("demo", "demo")
            compose.files()
            compose.openRow("Documents")
            compose.openRow("Harbour form.pdf")
            compose.until("pdf-page-0")
            compose.onNodeWithTag("pdf-more").performClick()
            compose.until("pdf-menu-fill")
            compose.onNodeWithTag("pdf-menu-fill").performClick()
            compose.until("pdf-field-text")
            compose.onNodeWithTag("pdf-field-text").performTextClearance()
            compose.onNodeWithTag("pdf-field-text").performTextInput("Grace")
            scenario.onActivity { a ->
                a.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(Device.origin + "/s/AbC123"))
                    .setClass(a, MainActivity::class.java)
                    .putExtra(LaunchOrigin.EXTRA, Device.origin))
            }
            compose.until("share-page")
            compose.waitUntilDoesNotExist(hasTestTag("pdf-screen"), WAIT)
            Device.shot("pdf-link-over")
            var web = ""
            compose.waitUntil(WAIT * 2) {
                web = Device.web("GET", "/standin/pdf?path=/Documents/Harbour%20form.pdf").second
                web.contains("\"name\":[\"Grace\"]")
            }
        }
    }

    @Test
    fun readAnnotateFillAndSign() {
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
            compose.files()
            compose.openRow("Documents")
            compose.openRow("Harbour form.pdf")
            compose.until("pdf-screen")
            compose.until("pdf-page-0")
            compose.waitUntil(WAIT) { Timings.last(FIRST_PAGE) != null }
            Device.record("pdf-first-page-debug", Timings.last(FIRST_PAGE)!!)
            // The picture is set; the shot waits for the frame showing it.
            compose.waitForIdle()
            Device.shot("pdf-reader")

            // Read: the PDF joins the Library, and the menu's Read is
            // then off (it is there already).
            compose.onNodeWithTag("pdf-more").performClick()
            compose.until("pdf-menu-read")
            Device.shot("pdf-menu-read")
            compose.onNodeWithTag("pdf-menu-read").performClick()
            compose.waitUntil(WAIT) {
                if (compose.onAllNodes(hasTestTag("pdf-menu-read")).fetchSemanticsNodes().isEmpty()) {
                    compose.onNodeWithTag("pdf-more").performClick()
                    compose.waitForIdle()
                }
                val off = compose.onAllNodes(hasTestTag("pdf-menu-read") and androidx.compose.ui.test.isNotEnabled()).fetchSemanticsNodes().isNotEmpty()
                if (!off) androidx.test.platform.app.InstrumentationRegistry.getInstrumentation().sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
                off
            }
            androidx.test.platform.app.InstrumentationRegistry.getInstrumentation().sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
            compose.waitUntil(WAIT) { compose.onAllNodes(hasTestTag("pdf-menu-read")).fetchSemanticsNodes().isEmpty() }

            // The contents (the bar's own button) and the pages.
            compose.onNodeWithTag("pdf-outline").performClick()
            compose.until("pdf-outline-sheet")
            Device.shot("pdf-outline")
            compose.onNodeWithTag("pdf-outline-1").performClick()
            compose.onNodeWithTag("pdf-more").performClick()
            compose.onNodeWithTag("pdf-menu-pages").performClick()
            compose.until("pdf-pages-sheet")
            compose.until("pdf-thumb-1")
            Device.shot("pdf-pages")
            compose.onNodeWithTag("pdf-thumb-0").performClick()

            // Search: hits listed as found.
            compose.onNodeWithTag("pdf-search").performClick()
            compose.onNodeWithTag("pdf-search-field").performTextInput("harbour office")
            compose.until("pdf-hit-1")
            Device.shot("pdf-search")
            compose.onNodeWithTag("pdf-hit-1").performClick()
            compose.onNodeWithTag("pdf-search-close").performClick()
            // The hit may be on a later page, and on a tablet the first
            // page is then out of the list: back to it through the pages.
            compose.onNodeWithTag("pdf-more").performClick()
            compose.onNodeWithTag("pdf-menu-pages").performClick()
            compose.until("pdf-thumb-0")
            compose.onNodeWithTag("pdf-thumb-0").performClick()
            compose.until("pdf-page-0")

            // Annotate: a pen stroke, a rectangle, undo and redo.
            compose.onNodeWithTag("pdf-annotate").performClick()
            compose.until("pdf-annotate-bar")
            compose.onNodeWithTag("pdf-tool-pen").performClick()
            compose.onNodeWithTag("pdf-page-0").performTouchInput {
                swipe(Offset(width * 0.15f, height * 0.12f), Offset(width * 0.55f, height * 0.16f), 300)
            }
            compose.waitUntil(WAIT) { compose.onNodeWithTag("pdf-undo").fetchSemanticsNode().config.contains(androidx.compose.ui.semantics.SemanticsProperties.Disabled).not() }
            compose.onNodeWithTag("pdf-tool-rectangle").performClick()
            compose.onNodeWithTag("pdf-page-0").performTouchInput {
                swipe(Offset(width * 0.15f, height * 0.25f), Offset(width * 0.45f, height * 0.32f), 300)
            }
            compose.waitForIdle()
            Device.shot("pdf-annotate")
            compose.onNodeWithTag("pdf-undo").performClick()
            compose.waitForIdle()
            compose.onNodeWithTag("pdf-redo").performClick()
            compose.onNodeWithTag("pdf-tool-text").performClick()
            compose.onNodeWithTag("pdf-page-0").performTouchInput { click(Offset(width * 0.5f, height * 0.08f)) }
            compose.until("pdf-textbox-field")
            correctText("pdf-textbox-field")
            compose.onNodeWithTag("pdf-textbox-place").performClick()

            // Printed boxes take marks, even with no form field there.
            for ((i, mark) in listOf("tick", "cross", "dot").withIndex()) {
                compose.onNodeWithTag("pdf-marks").performClick()
                compose.until("pdf-tool-$mark")
                if (i == 0) Device.shot("pdf-marks")
                compose.onNodeWithTag("pdf-tool-$mark").performClick()
                compose.onNodeWithTag("pdf-page-0").performTouchInput { click(Offset(width * (0.62f + i * 0.06f), height * 0.2f)) }
            }
            compose.onNodeWithTag("pdf-tool-eraser").assertIsDisplayed().performClick()
            compose.onNodeWithTag("pdf-page-0").performTouchInput { click(Offset(width * 0.74f, height * 0.2f)) }
            Device.shot("pdf-delete")
            compose.onNodeWithTag("pdf-annotate-done").performClick()

            // Fill: the first field, then the tick box by Next.
            compose.onNodeWithTag("pdf-more").performClick()
            compose.onNodeWithTag("pdf-menu-fill").performClick()
            compose.until("pdf-form-bar")
            compose.onNodeWithTag("pdf-field-text").performTextInput("Initial")
            Device.shot("pdf-fill")
            compose.onNodeWithTag("pdf-field-next").performClick()
            compose.until("pdf-field-check")
            compose.onNodeWithTag("pdf-field-check").performClick()
            compose.onNodeWithTag("pdf-field-next").performClick()
            compose.until("pdf-field-radio-large")
            compose.onNodeWithTag("pdf-field-radio-large").performClick()
            compose.onNodeWithTag("pdf-field-next").performClick()
            compose.until("pdf-field-choice")
            compose.onNodeWithTag("pdf-field-choice").performClick()
            compose.until("pdf-option-Blue")
            compose.onNodeWithTag("pdf-option-Blue").performClick()
            compose.waitForIdle()
            Device.shot("pdf-fill-choice")
            compose.onNodeWithTag("pdf-field-done").performClick()

            // Sign from the edited field, without pressing Done first.
            compose.onNodeWithTag("pdf-more").performClick()
            compose.onNodeWithTag("pdf-menu-fill").performClick()
            compose.until("pdf-field-text")
            compose.onNodeWithTag("pdf-field-text").assertTextEquals("Initial")
            correctText("pdf-field-text")
            compose.onNodeWithTag("pdf-more").performClick()
            compose.onNodeWithTag("pdf-menu-sign").performClick()
            compose.until("pdf-sign-pad")
            compose.onNodeWithTag("pdf-sign-pad").performTouchInput {
                swipe(Offset(width * 0.1f, height * 0.6f), Offset(width * 0.8f, height * 0.4f), 300)
            }
            compose.waitForIdle()
            Device.shot("pdf-signature")
            compose.onNodeWithTag("pdf-sign-use").performClick()
            compose.until("pdf-sign-bar")
            compose.until("pdf-sign-name-date")
            // Sign on the second page so a reset to page one is visible.
            compose.onNodeWithTag("pdf-page-chip").performClick()
            compose.until("pdf-jump-field")
            compose.onNodeWithTag("pdf-jump-field").performTextInput("2")
            compose.onNodeWithTag("pdf-jump-go").performClick()
            compose.until("pdf-page-1")
            compose.onNodeWithTag("pdf-page-1").performTouchInput { click(Offset(width * 0.3f, height * 0.22f)) }
            compose.until("pdf-sign-box")
            // A certificate signature (the stand-in's Hearth one): "Show
            // name and date" is offered; turned off here.
            val nameDate = compose.onNodeWithTag("pdf-sign-name-date")
            if (nameDate.fetchSemanticsNode().config[SemanticsProperties.ToggleableState] == ToggleableState.On) nameDate.performClick()
            nameDate.assertIsOff()
            Device.shot("pdf-sign-place")
            compose.onNodeWithTag("pdf-sign-go").performClick()
            compose.waitUntil(WAIT * 2) { compose.onAllNodes(hasTestTag("pdf-sign-bar")).fetchSemanticsNodes().isEmpty() }
            compose.onNodeWithTag("pdf-page-1").assertIsDisplayed()
            compose.onNodeWithTag("pdf-page-chip").assertTextEquals("2 of 2")
            Device.shot("pdf-signed")
            // The signed reader still works before an explicit Back.
            compose.onNodeWithTag("pdf-annotate").performClick()
            compose.onNodeWithTag("pdf-tool-eraser").assertIsDisplayed()
            compose.onNodeWithTag("pdf-annotate-done").performClick()

            // Back to Files: what the web reads from Hearth.
            compose.onNodeWithTag("pdf-back").performClick()
            // Back in Documents (a folder: no places row there).
            compose.row("Harbour form.pdf")
            var web = ""
            compose.waitUntil(WAIT * 2) {
                web = Device.web("GET", "/standin/pdf?path=/Documents/Harbour%20form.pdf").second
                web.contains("\"markId\"")
            }
            assertTrue(web, web.contains("\"kind\":\"Ink\""))
            assertEquals(web, 2, Regex("\"kind\":\"Stamp\"").findAll(web).count())
            assertTrue(web, web.contains("\"kind\":\"FreeText\"") && web.contains("\"contents\":\"Ada\""))
            assertTrue(web, web.contains("\"kind\":\"Square\""))
            assertTrue(web, web.contains("\"name\":[\"Ada\"]"))
            assertFalse(web, web.contains("\"agree\":[\"Off\"]"))
            assertTrue(web, web.contains("\"size\":[\"large\"]"))
            assertTrue(web, web.contains("\"colour\":[\"Blue\"]"))
            assertTrue(web, web.contains("\"hideDetails\":true"))
            assertTrue(web, web.contains("\"page\":2"))
        }
    }
}
