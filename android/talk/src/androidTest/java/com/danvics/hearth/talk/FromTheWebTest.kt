package com.danvics.hearth.talk

import android.content.Intent
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTextInput
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import com.danvics.hearth.signin.ServerChoice
import com.danvics.hearth.talk.app.TalkActivity
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * What Hearth's web sends into a Standard chat, through the core from the
 * stand-in: links with their cards, a card that cannot be read (its words
 * stay), and a file of each kind a phone may not draw. BMP, HEIC and AVIF
 * are pictures; an SVG drawing, a page and a picture that is none are
 * files by their names. A tap on the drawing hands it out as text.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class FromTheWebTest {
    @get:Rule val compose = createEmptyComposeRule()

    /** Signed out, whatever an earlier flow left. */
    @org.junit.Before fun clean() = Shots.signedOut()

    /** Scrolls the column to the line that holds [words]. */
    private fun reveal(words: String) = compose.onNodeWithTag("messages").performScrollToNode(hasText(words, substring = true))

    private fun hasTestTagPrefix(prefix: String) = androidx.compose.ui.test.SemanticsMatcher("tag starts with $prefix") {
        it.config.getOrElseNullable(androidx.compose.ui.semantics.SemanticsProperties.TestTag) { null }?.startsWith(prefix) == true
    }

    /** How many of the lines on screen are pictures. */
    private fun pictures() = compose.onAllNodes(hasTestTagPrefix("picture:"), useUnmergedTree = true).fetchSemanticsNodes().size

    @Test
    fun cardsAndFilesFromTheWeb() {
        val ctx = InstrumentationRegistry.getInstrumentation().targetContext
        Shots.post("/standin/talk/from-web", "{}")
        ServerChoice.choose(ctx, Shots.origin)
        val opened = File(ctx.cacheDir, "opened").apply { deleteRecursively() }
        ActivityScenario.launch<TalkActivity>(Intent(ctx, TalkActivity::class.java)).use { Shots.guard("from-web") {
            compose.until("login")
            compose.onNodeWithTag("login").performTextInput("demo")
            compose.onNodeWithTag("password").performTextInput("demo")
            compose.onNodeWithTag("password").performImeAction()
            compose.until("row:From the web")
            compose.onNodeWithTag("row:From the web").performSemanticsAction(androidx.compose.ui.semantics.SemanticsActions.OnClick)
            compose.until("messages")

            // The newest: a picture that is none becomes a file once tried;
            // the AVIF and the HEIC above it are drawn.
            compose.waitUntilAtLeastOneExists(hasText("broken.png"), 30_000)
            Shots.shot("from-web-newest")
            assertTrue("AVIF or HEIC is a picture", pictures() > 0)
            reveal("scan")
            assertEquals("the HEIC is drawn", 0, compose.onAllNodes(hasText("IMG_1.HEIC")).fetchSemanticsNodes().size)
            reveal("scan")
            Shots.shot("from-web-pictures")
            reveal("page.html")
            Shots.shot("from-web-files")

            // The cards; the one that cannot be read left its words.
            reveal("Weather: ")
            reveal("Trains to Edale")
            compose.onNodeWithTag("messages").performScrollToNode(hasText("Kinder Scout"))
            assertTrue("the web's card is drawn", compose.onAllNodes(hasTestTagPrefix("linkcard:"), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty())
            Shots.shot("from-web-cards")

            // The drawing goes to another app as text, never as a drawing.
            reveal("drawing.svg")
            compose.onNode(hasText("drawing.svg")).performSemanticsAction(androidx.compose.ui.semantics.SemanticsActions.OnClick)
            compose.waitUntil(20_000) { opened.list().orEmpty().isNotEmpty() }
            assertEquals(listOf("drawing.svg.txt"), opened.list()!!.toList())
            // The system's own viewer, if it asks which: it shows the words.
            val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
            device.wait(Until.findObject(By.text("HTML Viewer")), 5_000)?.click()
            device.wait(Until.findObject(By.text("Just once").enabled(true)), 3_000)?.click()
            Thread.sleep(3_000)
            Shots.shot("from-web-drawing-opened")
            device.pressBack()
        } }
    }
}
