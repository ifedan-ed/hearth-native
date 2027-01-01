package com.danvics.hearth

import android.os.Handler
import android.os.Looper
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.hasAnyDescendant
import androidx.compose.ui.test.assertIsNotSelected
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextClearance
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.runner.lifecycle.ActivityLifecycleMonitorRegistry
import androidx.test.runner.lifecycle.Stage
import com.danvics.hearth.Flows.WAIT
import com.danvics.hearth.Flows.goTo
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.until
import com.danvics.hearth.aloud.Aloud
import com.danvics.hearth.aloud.SpeechEngine
import com.danvics.hearth.aloud.SpeechEngines
import com.danvics.hearth.app.Timings
import com.danvics.hearth.library.LibraryModel
import com.danvics.hearth.reader.ReaderActivity
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeoutOrNull
import org.junit.After
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The Library, native, signed in as demo against the stand-in's Library:
 * the shelf (Continue reading, the rows, a row's menu, the shelves), the
 * book opened in the reader at its place ("She stood and watched it"),
 * read aloud starting with that sentence and its highlight moving on, the
 * media notification, Contents' jump to chapter Two, Aa. Every screen is
 * kept; the spans recorded (the lane's benchmark run holds the budgets).
 *
 * Read aloud speaks through a timed engine (each piece "said" in
 * [PIECE_MS]): the emulator has no voice data to rely on, and the flow
 * checks the run, not the system's voice.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class LibraryFlowTest {
    @get:Rule val compose = createEmptyComposeRule()

    /** Says nothing, and ends each piece after [PIECE_MS]. */
    private class TimedSpeech : SpeechEngine {
        private val main = Handler(Looper.getMainLooper())
        private var pending: Runnable? = null

        override fun configure(language: String, voice: String, speed: Double) {}

        override fun speak(text: String, onDone: () -> Unit) {
            stop()
            val r = Runnable { onDone() }
            pending = r
            main.postDelayed(r, PIECE_MS)
        }

        override fun stop() {
            pending?.let(main::removeCallbacks)
            pending = null
        }

        override fun shutdown() = stop()
    }

    @Before fun clean() {
        Device.signedOut()
        Device.resetStandin()
        SpeechEngines.make = { TimedSpeech() }
        // The reader's look as new (an earlier run's Aa left its size).
        InstrumentationRegistry.getInstrumentation().targetContext
            .getSharedPreferences("reader", android.content.Context.MODE_PRIVATE).edit().clear().commit()
    }

    @After fun quiet() {
        InstrumentationRegistry.getInstrumentation().runOnMainSync { Aloud.stop() }
    }

    private fun reader(): ReaderActivity? {
        var found: ReaderActivity? = null
        InstrumentationRegistry.getInstrumentation().runOnMainSync {
            found = ActivityLifecycleMonitorRegistry.getInstance().getActivitiesInStage(Stage.RESUMED).filterIsInstance<ReaderActivity>().firstOrNull()
        }
        return found
    }

    /** The first words on the reader's screen, asked from the test's
     *  thread (the reader answers on the main thread; a page still
     *  loading gives null after a second). */
    private fun firstWords(): String? = runBlocking {
        withTimeoutOrNull(1_000) { reader()?.firstWordsOnScreen() }
    }

    /** The sheet tagged [tag] closed, its closing drawn to the end (a
     *  picture taken before would show it half way down). */
    private fun sheetGone(tag: String) {
        waitFor("$tag-gone") { compose.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().isEmpty() }
        compose.waitForIdle()
    }

    private fun waitFor(name: String, ok: () -> Boolean) {
        try {
            compose.waitUntil(WAIT) { ok() }
        } catch (e: androidx.compose.ui.test.ComposeTimeoutException) {
            Device.shot("failed-$name")
            throw AssertionError(name, e)
        }
    }

    /** The reader's bar (always shown, as the web's). */
    private fun bar() = compose.until("reader-contents")

    /** A PDF opened from the Library reads (Maintainer, 2026-12-07): the
     *  editing tools behind Edit, and the page turned to sent to Hearth as
     *  the reading place (the web's reader goes on from it). */
    @Test
    fun aLibraryPdfOpensToRead() {
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
            compose.goTo("nav:library")
            compose.until("library")
            compose.onNodeWithTag("kind:pdfs").performClick()
            compose.until("book:Field Guide")
            compose.onNodeWithTag("book:Field Guide").performClick()
            // To read: the tools behind Edit.
            compose.until("pdf-edit")
            check(compose.onAllNodes(hasTestTag("pdf-annotate")).fetchSemanticsNodes().isEmpty()) { "Annotate while reading" }
            compose.onNodeWithTag("pdf-more").performClick()
            compose.until("pdf-menu-jump")
            check(compose.onAllNodes(hasTestTag("pdf-menu-sign")).fetchSemanticsNodes().isEmpty()) { "Sign while reading" }
            Device.shot("library-pdf-reading")
            // Page 2: Hearth's reading place once the screen goes.
            compose.onNodeWithTag("pdf-menu-jump").performClick()
            compose.until("pdf-jump-field")
            compose.onNodeWithTag("pdf-jump-field").performTextInput("2")
            compose.onNodeWithTag("pdf-jump-go").performClick()
            Thread.sleep(2_000)
            compose.onNodeWithTag("pdf-back").performClick()
            waitFor("place sent") {
                val list = org.json.JSONObject(Device.web("GET", "/api/v1/reader/library").second).getJSONArray("items")
                (0 until list.length()).map { list.getJSONObject(it) }.any { it.optString("title").contains("Field Guide") && it.optDouble("percent") > 0 }
            }
            // Edit offers the tools.
            compose.until("book:Field Guide")
            compose.onNodeWithTag("book:Field Guide").performClick()
            compose.until("pdf-edit")
            compose.onNodeWithTag("pdf-edit").performClick()
            compose.until("pdf-annotate")
            Device.shot("library-pdf-editing")
            compose.onNodeWithTag("pdf-back").performClick()
        }
    }

    @Test
    fun shelfBookAndReadAloud() {
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
            Timings.start(LibraryModel.SHELF_SPAN)
            compose.goTo("nav:library")
            compose.until("library")
            waitFor("shelf") { compose.onAllNodes(hasTestTag("book:Harbour Lights")).fetchSemanticsNodes().isNotEmpty() }
            compose.until("continue:Harbour Lights")
            compose.waitForIdle()
            Device.shot("library-shelf")
            Timings.last(LibraryModel.SHELF_SPAN)?.let { Device.record("library-shelf-first-rows-debug", it) }

            // A row's menu; its shelves.
            compose.onNodeWithTag("book-menu:Harbour Lights").performClick()
            compose.until("book-sheet")
            Device.shot("library-menu")
            compose.onNodeWithTag("action:shelves").performClick()
            compose.until("shelves-sheet")
            Device.shot("library-shelves")
            Device.readShell("input keyevent 4")
            sheetGone("shelves-sheet")

            // The kinds and the search.
            compose.onNodeWithTag("kind:pdfs").performClick()
            compose.until("book:Field Guide")
            Device.shot("library-pdfs")
            compose.onNodeWithTag("kind:all").performClick()
            compose.onNodeWithTag("library-search").performTextInput("ellery")
            waitFor("search") { compose.onAllNodes(hasTestTag("book:Field Guide")).fetchSemanticsNodes().isEmpty() }
            compose.onNodeWithTag("library-search").performTextClearance()

            // The book, at its place.
            Timings.start(LibraryModel.OPEN_SPAN)
            compose.onNodeWithTag("book:Harbour Lights").performClick()
            waitFor("reader") { reader() != null }
            waitFor("opened") { Timings.last(LibraryModel.OPEN_SPAN) != null }
            Timings.last(LibraryModel.OPEN_SPAN)?.let { Device.record("library-book-open-debug", it) }
            var first: String? = null
            waitFor("at-place") {
                first = firstWords()
                first?.startsWith("She stood and watched it") == true
            }
            Device.shot("reader-page")

            // Read aloud from the sentence on screen; its highlight moves on.
            bar()
            compose.onNodeWithTag("reader-aloud").performClick()
            compose.until("aloud-bar")
            waitFor("aloud-start") { Aloud.state.value?.piece != null }
            val start = Aloud.state.value!!.piece!!
            assertTrue(start.text, start.text.startsWith("She stood and watched it"))
            Device.shot("reader-aloud")
            waitFor("aloud-advance") { (Aloud.state.value?.piece?.start ?: 0u) > start.start }
            assertTrue(Aloud.state.value!!.piece!!.text.startsWith("The flame did not flicker"))
            Device.shot("reader-aloud-next")
            // The media notification, in the system's shade.
            Device.readShell("cmd statusbar expand-notifications")
            Thread.sleep(1500)
            Device.screencap("aloud-notification")
            Device.readShell("cmd statusbar collapse")
            Thread.sleep(500)
            compose.onNodeWithTag("aloud-toggle").performClick()
            waitFor("aloud-paused") { Aloud.state.value?.playing == false }
            compose.onNodeWithTag("aloud-stop").performClick()

            // Contents: chapter Two.
            bar()
            compose.onNodeWithTag("reader-contents").performClick()
            compose.until("contents")
            Device.shot("reader-contents")
            compose.onNodeWithTag("toc:Two: The Lamp").performClick()
            waitFor("jumped") { Timings.last(LibraryModel.JUMP_SPAN) != null }
            Timings.last(LibraryModel.JUMP_SPAN)?.let { Device.record("library-chapter-jump-debug", it) }
            waitFor("chapter-two") { firstWords()?.let { it.startsWith("Two") || it.startsWith("On the third night") } == true }
            // The sheet gone (the jump outruns its closing), and the foot
            // naming the chapter now shown.
            sheetGone("contents")
            waitFor("foot-two") {
                compose.onAllNodes(hasTestTag("reader-foot") and hasAnyDescendant(hasText("Two: The Lamp")))
                    .fetchSemanticsNodes().isNotEmpty()
            }
            Device.shot("reader-chapter-two")
            // Contents marks it as the chapter read.
            compose.onNodeWithTag("reader-contents").performClick()
            compose.until("contents")
            compose.onNodeWithTag("toc:Two: The Lamp").assertIsSelected()
            compose.onNodeWithTag("toc:One: The Quay").assertIsNotSelected()
            Device.readShell("input keyevent 4")
            sheetGone("contents")
            // And Hearth has the place in chapter Two (index 3 of the
            // spine: the note before it is outside the reading order).
            val id = reader()!!.intent.getLongExtra("file-id", 0)
            waitFor("saved-two") {
                val (code, body) = Device.web("POST", "/api/v1/reader/$id/open")
                code == 200 && org.json.JSONObject(body).getJSONObject("progress").getJSONObject("position").optInt("chapter", -1) == 3
            }

            // Closed and opened again once Hearth has the place: the book
            // opens at once in chapter Two (the place this device sent),
            // not at the open's older "She stood" first and then moved
            // there by Hearth's answer (the kept copy forgot a place once
            // it was sent: a second move in every reopen).
            val before = reader()
            // The keys are the book's again: a Back pressed while the
            // sheet's window is still being taken away goes to that
            // window and is lost.
            waitFor("book-focused") { before?.hasWindowFocus() == true }
            Device.readShell("input keyevent 4")
            waitFor("closed") { reader() == null }
            compose.until("library")
            // A place saved as the reader closed reaches Hearth first, so
            // the reopen reads the kept copy, not a place still waiting
            // on the device (which opened right before the fix too).
            Thread.sleep(1500)
            compose.onNodeWithTag("book:Harbour Lights").performClick()
            waitFor("reopened") { reader().let { it != null && it !== before } }
            waitFor("reopened-drawn") { firstWords() != null }
            val opened = reader()!!.openedAt().first
            assertTrue("reopened at $opened", opened?.endsWith("ch3.xhtml") == true)
            waitFor("reopened-two") { firstWords()?.let { it.startsWith("Two") || it.startsWith("On the third night") } == true }
            // Hearth's answer (the same place) has arrived and moved nothing.
            waitFor("reopened-answered") { reader()?.answered() == true }
            val moves = reader()!!.openedAt().second
            assertTrue("moved $moves time(s) after the reopen", moves == 0)
            Device.shot("reader-reopened")

            // Aa.
            bar()
            compose.onNodeWithTag("reader-look").performClick()
            compose.until("look")
            Device.shot("reader-look")
            // Pages instead of scroll: the same chapter, laid out in pages.
            compose.onNodeWithTag("layout:pages").performClick()
            Device.readShell("input keyevent 4")
            sheetGone("look")
            waitFor("pages") { firstWords() != null }
            Device.shot("reader-pages")
            Device.readShell("input keyevent 4")
            Device.screencap("library")
        }
    }

    private companion object {
        /** How long the timed engine takes to "say" a piece. */
        const val PIECE_MS = 1500L
    }

    /** A PDF whose folder the phone has never read, with Hearth out of
     *  reach: said; the tap did nothing. */
    @Test
    fun aLibraryPdfOutOfReachIsSaid() {
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
            compose.goTo("nav:library")
            compose.until("library")
            compose.onNodeWithTag("kind:pdfs").performClick()
            compose.until("book:Field Guide")
            Device.network(false)
            try {
                compose.onNodeWithTag("book:Field Guide").performClick()
                val said = InstrumentationRegistry.getInstrumentation().targetContext.getString(com.danvics.hearth.R.string.cannot_open_book)
                waitFor("cannot-open") { compose.onAllNodes(androidx.compose.ui.test.hasText(said)).fetchSemanticsNodes().isNotEmpty() }
                Device.shot("library-pdf-cannot-open")
            } finally {
                Device.network(true)
            }
        }
    }
}
