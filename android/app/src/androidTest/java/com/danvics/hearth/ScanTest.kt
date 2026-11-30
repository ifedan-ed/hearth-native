package com.danvics.hearth

import android.net.Uri
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextReplacement
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.Flows.WAIT
import com.danvics.hearth.Flows.files
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.row
import com.danvics.hearth.Flows.until
import com.danvics.hearth.files.Scan
import com.danvics.hearth.files.Scans
import com.danvics.hearth.files.ScanFormat
import com.danvics.hearth.files.TestSeams
import java.io.File
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Scanning: the scanner's result (a stand-in scan: Google's scanner is a
 * screen of its own a test cannot drive) is named, saved as a PDF into the
 * folder chosen, and uploaded; and as pictures, one per page.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class ScanTest {
    @get:Rule val compose = createEmptyComposeRule()

    @Before fun clean() {
        Device.signedOut()
        Device.resetStandin()
    }

    @After fun seams() {
        TestSeams.scan = null
        Device.resetStandin()
    }

    /** A scan as the scanner hands it: a PDF and two pages' pictures. */
    private fun fakeScan(): Scan {
        val dir = File(InstrumentationRegistry.getInstrumentation().targetContext.cacheDir, "scan-test").apply { mkdirs() }
        val pdf = File(dir, "scan.pdf").apply { writeText("%PDF-1.4\n%%EOF\n") }
        val pages = (1..2).map { File(dir, "page$it.jpg").apply { writeBytes(byteArrayOf(0xFF.toByte(), 0xD8.toByte(), 0xFF.toByte(), 0xD9.toByte())) } }
        return Scan(Uri.fromFile(pdf), pages.map(Uri::fromFile))
    }

    /** Opens New (the round button on phones, Files' own on tablets) and Scan. */
    private fun scan() {
        val tag = if (compose.onAllNodes(hasTestTag("new"), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()) "new" else "plus"
        compose.onNodeWithTag(tag, useUnmergedTree = true).performClick()
        compose.until("new-scan")
        compose.onNodeWithTag("new-scan", useUnmergedTree = true).performClick()
        compose.until("scan-name")
    }

    @Test
    fun aScanIsSavedAsAPdfAndAsPictures() {
        TestSeams.scan = ::fakeScan
        Device.launch().use {
            compose.password("demo", "demo")
            compose.files()
            compose.row("Documents")
            scan()
            Device.shot("scan-save")
            compose.onNodeWithTag("scan-name").performTextReplacement("Receipt")
            compose.onNodeWithTag("scan-save").performClick()
            compose.waitUntilExactlyOneExists(hasTestTag("row:Receipt.pdf"), 60_000)
            Device.shot("scan-saved")

            scan()
            compose.onNodeWithTag("scan-name").performTextReplacement("Notes page")
            compose.onNodeWithTag("scan-format:Pictures").performClick()
            compose.onNodeWithTag("scan-save").performClick()
            compose.waitUntilExactlyOneExists(hasTestTag("row:Notes page - 1.jpg"), 60_000)
            compose.waitUntilExactlyOneExists(hasTestTag("row:Notes page - 2.jpg"), WAIT)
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
