package com.danvics.hearth

import android.graphics.Bitmap
import android.net.Uri
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.Flows.files
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.row
import com.danvics.hearth.Flows.until
import com.danvics.hearth.files.Scan
import com.danvics.hearth.files.TestSeams
import com.danvics.hearth.shortcuts.AppShortcuts
import com.danvics.hearth.shortcuts.RecentShortcuts
import java.io.File
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The quick actions and the recent files' shortcuts: signed in, the
 * launcher holds shortcuts to the newest recent files, and the four fixed
 * ones are published from shortcuts.xml; each action's intent (what a
 * shortcut fires) opens its place: Files' search, the scan's save dialog
 * (a stand-in scan: Google's scanner is a screen a test cannot drive),
 * a new note, a recent file. Signing out removes the files' shortcuts.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class ShortcutsTest {
    @get:Rule val compose = createEmptyComposeRule()

    private val context get() = InstrumentationRegistry.getInstrumentation().targetContext

    @Before fun clean() {
        Device.signedOut()
        Device.resetStandin()
        RecentShortcuts.clear(context)
    }

    @After fun seams() {
        TestSeams.scan = null
        Device.resetStandin()
    }

    private fun fileShortcuts() = ShortcutManagerCompat.getDynamicShortcuts(context).map { it.id }

    /** A scan as the scanner hands it: its pages only (the scan screen
     *  makes the PDF), each a real picture the screen can show. */
    private fun fakeScan(): Scan {
        val dir = File(context.cacheDir, "scan-test").apply { mkdirs() }
        val page = File(dir, "page1.jpg").apply {
            val b = Bitmap.createBitmap(310, 438, Bitmap.Config.ARGB_8888).apply { eraseColor(android.graphics.Color.WHITE) }
            outputStream().use { b.compress(Bitmap.CompressFormat.JPEG, 85, it) }
        }
        return Scan(listOf(Uri.fromFile(page)))
    }

    @Test
    fun theLauncherHasTheFixedShortcutsAndTheRecentFiles() {
        val fixed = ShortcutManagerCompat.getShortcuts(context, ShortcutManagerCompat.FLAG_MATCH_MANIFEST).map { it.id }
        assertEquals(setOf("new-note", "quick-note", "scan", "search", "new-task"), fixed.toSet())
        assertTrue(fileShortcuts().isEmpty())

        Device.launch().use {
            compose.password("demo", "demo")
            compose.files()
            compose.row("Documents")
            // After the first screen has settled: the newest recent files.
            // Waited for through the test's clock: the app's own wait
            // before publishing runs on it.
            compose.waitUntil(Flows.WAIT) { fileShortcuts().isNotEmpty() }
            val ids = fileShortcuts()
            assertTrue("$ids", ids.size <= RecentShortcuts.MAX && ids.all { it.startsWith("file:/") })

            // Signing out removes them.
            compose.onNodeWithTag("account").performClick()
            compose.until("settings")
            compose.onNodeWithTag("sign-out").performScrollTo().performClick()
            compose.until("sign-out-confirm")
            compose.onNodeWithTag("sign-out-confirm").performClick()
            compose.until("login")
            compose.waitUntil(Flows.WAIT) { fileShortcuts().isEmpty() }
        }
    }

    @Test
    fun eachQuickActionOpensItsPlace() {
        Device.launch().use {
            compose.password("demo", "demo")
            compose.files()
            compose.row("Documents")
        }

        // Search: Files' search, ready for typing.
        Device.launchAction(AppShortcuts.SEARCH).use {
            compose.until("search-field")
            Device.shot("shortcut-search")
        }

        // Scan: the scanner, then its save dialog.
        TestSeams.scan = ::fakeScan
        Device.launchAction(AppShortcuts.SCAN).use {
            compose.until("scan-name")
            Device.shot("shortcut-scan")
        }
        TestSeams.scan = null

        // New note and Quick note: Notes, with a new note in the editor.
        for (action in listOf(AppShortcuts.NEW_NOTE, AppShortcuts.QUICK_NOTE)) {
            Device.launchAction(action).use {
                compose.until("note-editor")
                compose.until("note-title")
            }
        }

        // A recent file's shortcut: the file opens (a PDF, on the native
        // PDF screen over everything).
        Device.launchAction(AppShortcuts.OPEN_FILE, "/Documents/Contract.pdf").use {
            compose.until("pdf-screen")
            Device.shot("shortcut-file")
        }
    }
}
