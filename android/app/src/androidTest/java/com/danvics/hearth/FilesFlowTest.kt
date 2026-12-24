package com.danvics.hearth

import com.danvics.hearth.shared.R as SharedR
import android.content.Intent
import android.net.Uri
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.click
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeRight
import androidx.lifecycle.Lifecycle
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.Flows.WAIT
import androidx.compose.ui.test.hasContentDescription
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import com.danvics.hearth.Flows.backIfShown
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.openRow
import com.danvics.hearth.Flows.files
import com.danvics.hearth.Flows.row
import com.danvics.hearth.Flows.shownRow
import com.danvics.hearth.Flows.until
import com.danvics.hearth.Flows.webContent
import com.danvics.hearth.Flows.officeContent
import com.danvics.hearth.app.MainActivity
import com.danvics.hearth.app.Timings
import com.danvics.hearth.files.FilesModel
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** Signed in as demo: Files, the 10,000-row folder, a file, Apps, Settings, sign-out. */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class FilesFlowTest {
    @get:Rule val compose = createEmptyComposeRule()

    @Before fun clean() = Device.signedOut()

    /** An App Link reaches the same resumed activity. Check both the
     *  intent Android delivered and the signed-in page Hearth opened. */
    private fun follow(scenario: ActivityScenario<MainActivity>, path: String) {
        val uri = Uri.parse(Device.origin + path)
        scenario.onActivity { a ->
            a.startActivity(Intent(Intent.ACTION_VIEW, uri)
                .setClass(a, MainActivity::class.java)
                .putExtra(com.danvics.hearth.app.LaunchOrigin.EXTRA, Device.origin))
        }
        compose.webContent(scenario, path)
        scenario.onActivity { a ->
            assertEquals(Lifecycle.State.RESUMED, a.lifecycle.currentState)
            assertEquals(Intent.ACTION_VIEW, a.intent.action)
            assertEquals(uri, a.intent.data)
        }
    }

    /** Back on the web page. A link just taken in can still pause the
     *  activity for a moment, and the test sees no screen while it is. */
    private fun closePage(back: String) {
        compose.waitUntil(WAIT) {
            runCatching { compose.onAllNodes(hasContentDescription(back)).fetchSemanticsNodes().size == 1 }.getOrDefault(false)
        }
        compose.onNode(hasContentDescription(back)).performClick()
        compose.waitUntilDoesNotExist(hasTestTag("web-page"), WAIT)
    }

    /** The stand-in advertises Spaces to this account. Its signed-in web
     *  screen shows the destination, and Back returns to the Files list. */
    @Test
    fun spacesOpensOverFiles() {
        Device.withNewIntents { scenario ->
            compose.password("demo", "demo")
            compose.files()
            compose.row("Documents")
            compose.onNodeWithTag("place:Spaces").performScrollTo().performClick()
            compose.webContent(scenario, "/spaces")
            Device.shot("spaces")
            val back = InstrumentationRegistry.getInstrumentation().targetContext.getString(SharedR.string.back)
            closePage(back)
            compose.until("places")
            compose.row("Documents")

            // These links arrive through the existing Files App Link.
            follow(scenario, "/files/spaces")
            Flows.inPage(scenario, "/files/spaces", "document.querySelector('a').click()")
            compose.webContent(scenario, "/further/files/spaces")
            // Replace the first sheet without closing it. Following the
            // first link again must open it at the requested page.
            // (One version of a file is the web's; a plain number is native.)
            follow(scenario, "/files/id/45?version=2")
            follow(scenario, "/files/spaces")
            closePage(back)
            compose.until("places")
            compose.row("Documents")
        }
    }

    @Test
    fun demoBrowsesAndSignsOut() {
        Device.withNewIntents { scenario ->
            compose.until("login")
            Device.shot("signin")
            compose.password("demo", "demo")
            // Signed in, the app opens on Home: the round actions, the recent files.
            compose.until("home")
            Device.shot("home")

            // The bell: Hearth's three notifications; one marked read by a
            // swipe towards the end, then all from the menu; Hearth has
            // none unread after (BellFlowTest has the rest).
            compose.onNodeWithTag("bell").performClick()
            compose.waitUntilExactlyOneExists(hasTestTag("bell-unread:3"), WAIT)
            Device.shot("bell")
            compose.onNodeWithTag("bell-item:3").performTouchInput { swipeRight() }
            compose.waitUntilExactlyOneExists(hasTestTag("bell-read:3"), WAIT)
            compose.onNodeWithTag("bell-more").performClick()
            compose.onNodeWithTag("bell-read-all").performClick()
            compose.waitUntilExactlyOneExists(hasTestTag("bell-read:1"), WAIT)
            // The marks are the device's at once and reach Hearth through the
            // bell's outbox a moment later: Hearth is waited for, not read once.
            compose.waitUntil(20_000) { Device.web("GET", "/api/v1/notifications").second.contains("\"unread\":0") }
            Device.shot("bell-read")
            androidx.test.platform.app.InstrumentationRegistry.getInstrumentation().sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
            compose.waitUntilDoesNotExist(hasTestTag("bell-sheet"), WAIT)
            compose.files()
            compose.row("Documents")
            compose.row("Welcome.txt")
            Device.shot("files")

            // /Big from Hearth, then again from the cache. Both are recorded;
            // the budget (plan 5.4: first rows in 50 ms) is judged by the
            // emulator lane on the benchmark build, since a debuggable
            // build's Compose runs several times slower than an installed
            // app's.
            compose.openRow("Big")
            compose.row("folder 00000")
            Device.shot("big")
            Timings.last(FilesModel.firstRowsSpan("/Big"))?.let { Device.record("big-first-open-debug", it) }
            compose.backIfShown()
            compose.row("Documents")
            compose.openRow("Big")
            compose.row("folder 00000")
            val cached = Timings.last(FilesModel.firstRowsSpan("/Big")) ?: error("no first-rows span")
            Device.record("big-first-rows-cached-debug", cached)
            compose.backIfShown()

            // A file's details: from its sheet (a tap opens the file).
            compose.shownRow("Welcome.txt")
            compose.onNodeWithTag("menu:Welcome.txt", useUnmergedTree = true).performClick()
            compose.onNodeWithTag("action:details", useUnmergedTree = true).performClick()
            compose.waitUntilExactlyOneExists(hasTestTag("details"), WAIT)
            Device.shot("details")
            compose.backIfShown()

            // The Library: native (LibraryFlowTest walks it). Notes is
            // native; Talk is Hearth Talk, an app of its own: no place here.
            compose.until("nav:library")
            assertTrue(compose.onAllNodes(hasTestTag("nav:talk")).fetchSemanticsNodes().isEmpty())
            compose.onNodeWithTag("nav:library").performClick()
            compose.until("library")
            compose.onNodeWithTag("nav:files").performClick()

            // A page of Hearth the app has no screen for (a Calendar link):
            // Hearth's web screen over everything, through a ticket (the
            // stand-in's plain page).
            follow(scenario, "/calendar")
            Device.shot("web-screen")
            // The page is told how much of its foot the app covers.
            val inset = Flows.inPage(scenario, "/calendar", "getComputedStyle(document.documentElement).getPropertyValue('--app-bottom-inset').trim()").trim('"')
            assertTrue("covered foot: $inset", Regex("\\d+px").matches(inset))
            // Back in the bar walks the page's own history.
            val back = androidx.test.platform.app.InstrumentationRegistry.getInstrumentation().targetContext.getString(SharedR.string.back)
            // A tap of a finger (a script's click has no user gesture, and
            // Chromium then leaves the page it left out of back's history).
            val at = Flows.inPage(scenario, "/calendar", "(()=>{const b=document.querySelector('a').getBoundingClientRect();return [(b.left+b.width/2)*devicePixelRatio,(b.top+b.height/2)*devicePixelRatio]})()")
                .trim('[', ']').split(',').map { it.trim().toFloat() }
            compose.onNode(hasTestTag("web-page") and androidx.compose.ui.test.SemanticsMatcher.expectValue(com.danvics.hearth.links.WebPath, "/calendar")).performTouchInput { click(androidx.compose.ui.geometry.Offset(at[0], at[1])) }
            compose.webContent(scenario, "/further/calendar")
            compose.waitUntilAtLeastOneExists(hasContentDescription(back), WAIT)
            Device.shot("web-further")
            compose.onNode(hasContentDescription(back)).performClick()
            compose.webContent(scenario, "/calendar")
            compose.onNode(hasContentDescription(back)).performClick()
            // New note: Notes with a new note in the native editor (the New
            // button's sheet on phones, Files' New menu on tablets).
            compose.files()
            compose.row("Documents")
            val noteTag = if (compose.onAllNodes(hasTestTag("new"), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()) "new" else "plus"
            compose.onNodeWithTag(noteTag, useUnmergedTree = true).performClick()
            compose.until("new-note")
            compose.onNodeWithTag("new-note", useUnmergedTree = true).performClick()
            compose.until("note-editor")
            Device.shot("new-note")
            // Left empty, the new note is dropped (Apple Notes' way).
            compose.backIfShown()
            // New text file: Text.txt made in My files and open in the
            // editor; its words on Hearth after Done.
            compose.files()
            compose.row("Documents")
            val newTag = if (compose.onAllNodes(hasTestTag("new"), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()) "new" else "plus"
            compose.onNodeWithTag(newTag, useUnmergedTree = true).performClick()
            compose.until("new-text")
            assertTrue("New note in Files' New", compose.onAllNodes(hasTestTag("new-note"), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty())
            assertTrue("Quick capture in Files' New", compose.onAllNodes(hasTestTag("new-capture"), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty())
            Device.shot("new-menu")
            compose.onNodeWithTag("new-text", useUnmergedTree = true).performClick()
            compose.until("text-editor")
            compose.onNodeWithTag("text-editor").performTextInput("Shopping list")
            compose.waitForIdle()
            Device.shot("new-text")
            compose.onNodeWithTag("text-editor-done").performClick()
            compose.until("text-viewer-edit")
            compose.waitUntil(40_000) { Device.web("GET", "/api/v1/files/content?path=/Text.txt").second == "Shopping list" }
            compose.onNodeWithTag("text-viewer-close").performClick()
            compose.row("Text.txt")
            // An office document opens in Hearth Office, full screen, with
            // its name in the bar; back returns to Files.
            compose.files()
            compose.openRow("Budget 2026.xlsx")
            compose.officeContent(scenario, "/office/6", "Budget 2026.xlsx")
            Device.shot("office-web")
            compose.backIfShown()
            // The New button's sheet (phones), from Home.
            compose.onNodeWithTag("nav:home").performClick()
            compose.until("home")
            if (compose.onAllNodes(hasTestTag("plus")).fetchSemanticsNodes().isNotEmpty()) {
                compose.onNodeWithTag("plus").performClick()
                compose.until("new-sheet")
                Device.shot("new-sheet")
                InstrumentationRegistry.getInstrumentation().sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
                compose.until("home")
            }
            compose.files()
            compose.row("Documents")

            compose.onNodeWithTag("account").performClick()
            compose.waitUntilExactlyOneExists(hasTestTag("settings"), WAIT)
            Device.shot("settings")
            // The Reader's speed: its value on the label's line, above the
            // slider, in the size of the other rows' values (it was the
            // row's trailing content, in the smallest label size).
            compose.onNodeWithTag("settings").performScrollToNode(hasTestTag("reader-speed"))
            val speedValue = compose.onNodeWithTag("reader-speed-value", useUnmergedTree = true).fetchSemanticsNode().boundsInRoot
            val speedSlider = compose.onNodeWithTag("reader-speed", useUnmergedTree = true).fetchSemanticsNode().boundsInRoot
            check(speedValue.bottom <= speedSlider.top + 1f) { "the speed's value $speedValue is not above its slider $speedSlider" }
            val density = InstrumentationRegistry.getInstrumentation().targetContext.resources.displayMetrics.density
            check(speedValue.height >= 16f * density) { "the speed's value is drawn small: ${speedValue.height / density} dp high" }
            Device.shot("settings-reader")
            // Sync is on tablets only (the app's sidebar from 600 dp); a
            // phone shows no such section.
            val wide = InstrumentationRegistry.getInstrumentation().targetContext.resources.configuration.screenWidthDp >= 600
            if (wide) {
                connect(scenario)
            } else {
                compose.waitUntilDoesNotExist(hasTestTag("connect"), WAIT)
                compose.waitUntilExactlyOneExists(hasTestTag("settings"), WAIT)
            }

            // Report a problem: the person's words, then Send; the row
            // says Sent and Hearth has the words with the log.
            compose.onNodeWithTag("report-problem").performScrollTo().performClick()
            compose.waitUntilExactlyOneExists(hasTestTag("report-words"), WAIT)
            compose.onNodeWithTag("report-words").performTextInput("The list stopped scrolling")
            Device.shot("settings-report-words")
            compose.onNodeWithTag("report-send").performClick()
            compose.waitUntilExactlyOneExists(androidx.compose.ui.test.hasText("Sent"), WAIT)
            check(Device.web("GET", "/standin/reports").second.contains("The list stopped scrolling")) { "the words did not reach Hearth" }
            Device.shot("settings-report-sent")

            compose.onNodeWithTag("sign-out").performScrollTo().performClick()
            compose.waitUntilExactlyOneExists(hasTestTag("sign-out-confirm"), WAIT)
            Device.shot("sign-out")
            compose.onNodeWithTag("sign-out-confirm").performClick()
            compose.waitUntilExactlyOneExists(hasTestTag("login"), WAIT)
            Device.screencap("demo")
        }
    }

    /** Connect this device: Hearth's page opens in a browser tab, the
     *  stand-in approves at its second poll, and Settings shows it. */
    private fun connect(scenario: ActivityScenario<MainActivity>) {
        val ctx = InstrumentationRegistry.getInstrumentation().targetContext
        val browser = ctx.packageManager.resolveActivity(Intent(Intent.ACTION_VIEW, Uri.parse("http://example.org")), 0) != null
        // Below the fold at large text (the Reader section sits above Sync).
        compose.onNodeWithTag("connect").performScrollTo().performClick()
        if (browser) {
            // Back from the browser tab to the app (it polls meanwhile).
            Device.backToApp(scenario)
            compose.waitUntilExactlyOneExists(hasTestTag("sync-connected"), WAIT)
        } else {
            compose.waitUntilExactlyOneExists(hasText(ctx.getString(R.string.no_browser)), WAIT)
        }
        Device.shot("settings-connected")
    }
}
