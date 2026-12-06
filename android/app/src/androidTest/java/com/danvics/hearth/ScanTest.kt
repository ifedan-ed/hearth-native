package com.danvics.hearth

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.net.Uri
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.TouchInjectionScope
import androidx.compose.ui.test.hasAnyDescendant
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipe
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.Flows.WAIT
import com.danvics.hearth.Flows.files
import com.danvics.hearth.Flows.openRow
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.row
import com.danvics.hearth.Flows.until
import com.danvics.hearth.files.Scan
import com.danvics.hearth.files.ScanFormat
import com.danvics.hearth.files.Scans
import com.danvics.hearth.files.TestSeams
import java.io.File
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Scanning: the scanner's pages (a stand-in scan: Google's scanner is a
 * screen of its own a test cannot drive) arranged on Scan's one screen
 * (a page dragged before another, one turned, one cropped, pages added
 * and one deleted), saved as one PDF into the folder chosen and uploaded
 * with the pages as arranged; and as pictures, one per page.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class ScanTest {
    @get:Rule val compose = createEmptyComposeRule()

    /** How many pages the stand-in scanner has made (each its number). */
    private var made = 0

    @Before fun clean() {
        Device.signedOut()
        Device.resetStandin()
        made = 0
    }

    @After fun seams() {
        TestSeams.scan = null
        Device.resetStandin()
    }

    /** Two pages as the scanner hands them: JPEGs of a printed page,
     *  upright, each with its number and a shade of its own (so the grid
     *  shows which is which). */
    private fun fakeScan(): Scan {
        val dir = File(InstrumentationRegistry.getInstrumentation().targetContext.cacheDir, "scan-test").apply { mkdirs() }
        val shades = listOf(Color.rgb(250, 248, 240), Color.rgb(232, 240, 250), Color.rgb(240, 250, 236), Color.rgb(250, 236, 236))
        val pages = (1..2).map {
            val n = made++
            File(dir, "page$n.jpg").apply {
                val b = Bitmap.createBitmap(620, 877, Bitmap.Config.ARGB_8888).apply { eraseColor(shades[n % shades.size]) }
                val c = Canvas(b)
                val ink = Paint().apply { color = Color.rgb(90, 90, 96) }
                for (line in 0 until 16) c.drawRect(60f, 90f + line * 40f, if (line % 5 == 4) 330f else 560f, 104f + line * 40f, ink)
                ink.textSize = 120f
                c.drawText("${n + 1}", 270f, 820f, ink)
                outputStream().use { b.compress(Bitmap.CompressFormat.JPEG, 85, it) }
            }
        }
        return Scan(pages.map(Uri::fromFile))
    }

    /** Opens New (the round button on phones, Files' own on tablets) and Scan. */
    private fun scan() {
        val tag = if (compose.onAllNodes(hasTestTag("new"), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()) "new" else "plus"
        compose.onNodeWithTag(tag, useUnmergedTree = true).performClick()
        compose.until("new-scan")
        compose.onNodeWithTag("new-scan", useUnmergedTree = true).performClick()
        compose.until("scan-screen")
    }

    /** Page [from] lifted by a long press and dragged over each page of
     *  [over] in turn (positions as laid out before the drag, counted
     *  from 1), dropped on the last. With [rest] the finger rests on each
     *  page for a frame, as a slow finger does; without, the whole drag is
     *  one swipe with no frame between its moves (a finger faster than
     *  the screen). The long press's timeout runs on the test's clock,
     *  which stands still while one performTouchInput sends its events:
     *  the clock is moved on between the press and the drag. */
    private fun drag(from: Int, vararg over: Int, rest: Boolean = true) {
        val grid = compose.onNodeWithTag("scan-grid").fetchSemanticsNode().boundsInRoot.topLeft
        fun at(n: Int) = compose.onNodeWithTag("scan-page:$n").fetchSemanticsNode().boundsInRoot.center - grid
        val start = at(from)
        val stops = over.map(::at)
        compose.onNodeWithTag("scan-grid").performTouchInput { down(start) }
        compose.mainClock.advanceTimeBy(1_000)
        compose.onNodeWithTag("scan-grid").performTouchInput { moveTo(start + Offset(-8f, 0f), delayMillis = 50) }
        var here = start
        val path: TouchInjectionScope.(Offset) -> Unit = { stop ->
            for (k in 1..8) moveTo(here + (stop - here) * (k / 8f), delayMillis = 15)
            moveTo(stop + Offset(-4f, 0f), delayMillis = 15)
            here = stop + Offset(-4f, 0f)
        }
        if (rest) {
            for (stop in stops) {
                compose.onNodeWithTag("scan-grid").performTouchInput { path(stop) }
                compose.waitForIdle()
            }
            compose.onNodeWithTag("scan-grid").performTouchInput { up() }
        } else {
            compose.onNodeWithTag("scan-grid").performTouchInput {
                for (stop in stops) path(stop)
                up()
            }
        }
    }

    /** Whether page [n] shows the picture tagged [tag]. The page is
     *  clickable, so the merged tree folds its picture into it: the
     *  unmerged tree keeps the picture as its descendant. */
    private fun pageShows(n: Int, tag: String): Boolean =
        compose.onAllNodes(hasTestTag("scan-page:$n") and hasAnyDescendant(hasTestTag(tag)), useUnmergedTree = true)
            .fetchSemanticsNodes().isNotEmpty()

    /** Scrolls the grid to [tag] and waits for it. */
    private fun shown(tag: String) {
        compose.waitUntil(WAIT) {
            if (compose.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty()) return@waitUntil true
            runCatching { compose.onNodeWithTag("scan-grid").performScrollToNode(hasTestTag(tag)) }
            false
        }
    }

    /** How many pages the PDF at [path] has, read from the stand-in. */
    private fun pdfPages(path: String): Int {
        val (status, body) = Device.web("GET", "/api/v1/files/content?path=" + Uri.encode(path))
        check(status == 200) { "content $status" }
        return Regex("/Type /Page ").findAll(body).count()
    }

    @Test
    fun aScanIsArrangedAndSavedAsAPdf() {
        TestSeams.scan = ::fakeScan
        Device.launch().use {
            compose.password("demo", "demo")
            compose.files()
            compose.openRow("Documents")
            scan()
            shown("scan-page:2")
            compose.waitForIdle()
            Device.shot("scan-arrange")

            // Page 2 lifted by a long press and dragged before page 1. The
            // check is read first while it must fail, so a pass after the
            // drag means the page moved.
            compose.waitUntil(WAIT) { pageShows(1, "scan-file:page-1.jpg") && pageShows(2, "scan-file:page-2.jpg") }
            assertFalse(pageShows(1, "scan-file:page-2.jpg"))
            drag(2, 1)
            compose.waitUntil(WAIT) {
                pageShows(1, "scan-file:page-2.jpg")
            }

            // The first page turned, then cropped by its corner.
            compose.onNodeWithTag("scan-page:1").performClick()
            compose.until("scan-page-sheet")
            Device.shot("scan-page-tools")
            compose.onNodeWithTag("scan-rotate").performClick()
            compose.onNodeWithTag("scan-crop").performClick()
            compose.until("scan-crop-screen")
            // The frame and its corners are drawn over the page once its
            // turned picture is decoded, off the main thread (the screen
            // opens at once, empty for that moment), so the corner is
            // waited for, not taken as soon as the screen is there.
            compose.until("scan-crop:br")
            compose.onNodeWithTag("scan-crop:br").performTouchInput { swipe(center, center - Offset(120f, 160f), 400) }
            compose.waitForIdle()
            Device.shot("scan-crop")
            compose.onNodeWithTag("scan-crop-done").performClick()

            // Two pages more (ids 2 and 3); the last dragged to the front
            // in one drag, over pages 3 and 2 on its way: three places.
            shown("scan-add")
            compose.onNodeWithTag("scan-add").performClick()
            shown("scan-page:4")
            compose.waitForIdle()
            compose.waitUntil(WAIT) { pageShows(4, "scan-id:3") }
            assertFalse(pageShows(1, "scan-id:3"))
            drag(4, 3, 2, 1)
            compose.waitUntil(WAIT) {
                pageShows(1, "scan-id:3")
            }
            compose.waitForIdle()
            Device.shot("scan-reordered")
            // Back to the end in one fast swipe over pages 2 and 3: every
            // place is right, not only the last.
            compose.waitUntil(WAIT) { pageShows(4, "scan-id:2") }
            assertFalse(pageShows(4, "scan-id:3"))
            drag(1, 2, 3, 4, rest = false)
            compose.waitUntil(WAIT) {
                pageShows(1, "scan-id:1") && pageShows(2, "scan-id:0") && pageShows(3, "scan-id:2") && pageShows(4, "scan-id:3")
            }
            compose.waitForIdle()
            Device.shot("scan-reordered-fast")
            // Then one deleted: three.
            shown("scan-page:4")
            compose.onNodeWithTag("scan-page:4").performClick()
            compose.until("scan-delete")
            compose.onNodeWithTag("scan-delete").performClick()
            compose.waitUntil(WAIT) { compose.onAllNodes(hasTestTag("scan-page:4")).fetchSemanticsNodes().isEmpty() }
            shown("scan-name")
            compose.waitForIdle()
            Device.shot("scan-save")

            compose.onNodeWithTag("scan-name").performTextReplacement("Receipt")
            compose.onNodeWithTag("scan-save").performClick()
            compose.row("Receipt.pdf", wait = 60_000)
            Device.shot("scan-saved")
            compose.waitUntil(WAIT) { runCatching { pdfPages("/Documents/Receipt.pdf") }.getOrDefault(0) == 3 }

            // As pictures: one per page.
            scan()
            shown("scan-name")
            compose.onNodeWithTag("scan-name").performTextReplacement("Notes page")
            compose.onNodeWithTag("scan-format:Pictures").performClick()
            compose.onNodeWithTag("scan-save").performClick()
            compose.row("Notes page - 1.jpg", wait = 60_000)
            compose.row("Notes page - 2.jpg")
        }
    }

    @Test
    fun namesCarryTheDateAndOneExtension() {
        val now = java.time.LocalDateTime.of(2026, 11, 29, 14, 5)
        assertEquals("Scan 2026-11-29 14.05", Scans.defaultName(now))
        assertEquals("Scan 2026-11-29 14.05.pdf", Scans.fileName(Scans.defaultName(now), ScanFormat.Pdf))
        assertEquals("Bill.pdf", Scans.fileName("Bill.pdf", ScanFormat.Pdf))
        assertEquals("Bill - 2.jpg", Scans.fileName("Bill", ScanFormat.Pictures, 2))
    }
}
