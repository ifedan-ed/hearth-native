package com.danvics.hearth

import android.graphics.Bitmap
import android.net.Uri
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasText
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
import com.danvics.hearth.app.Timings
import com.danvics.hearth.files.Scan
import com.danvics.hearth.files.TestSeams
import com.danvics.hearth.pdf.FIRST_PAGE
import com.danvics.hearth.shortcuts.AppShortcuts
import com.danvics.hearth.shortcuts.RecentShortcuts
import com.danvics.hearth.signin.ServerChoice
import java.io.File
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The quick actions and the recent files' shortcuts: signed in, the
 * launcher holds the newest file's shortcut and the fixed ones of
 * shortcuts.xml, the first of them Upload files, Upload photos and Scan (a
 * long press shows those and the file); each action's intent (what a
 * shortcut fires) opens its place: the system's picker, what is
 * picked made an upload, Files' search, the scan's save dialog
 * (a stand-in scan: Google's scanner is a screen a test cannot drive),
 * a new note, a recent file. Signing out removes the files' shortcuts,
 * and takes the name off one on the home screen.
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
        TestSeams.pickFiles = null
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
        assertEquals(setOf("upload-files", "upload-photos", "scan", "new-note", "quick-note", "search", "new-task"), fixed.toSet())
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
            assertTrue("$ids", ids.size <= RecentShortcuts.MAX && ids.all { it.startsWith("file:") })

            // What a long press shows: four, by the system's own order.
            val shown = ShortcutManagerCompat.getShortcuts(context, ShortcutManagerCompat.FLAG_MATCH_MANIFEST).sortedBy { it.rank }.take(3).map { it.id }
            assertEquals(listOf("upload-files", "upload-photos", "scan"), shown)
            assertEquals(1, ids.size)

            // Signing out removes them.
            signOut()
            compose.waitUntil(Flows.WAIT) { fileShortcuts().isEmpty() }
        }
    }

    private fun signOut() {
        compose.onNodeWithTag("account").performClick()
        compose.until("settings")
        compose.onNodeWithTag("sign-out").performScrollTo().performClick()
        compose.until("sign-out-confirm")
        compose.onNodeWithTag("sign-out-confirm").performClick()
        compose.until("login")
    }

    /** Signs in as [user] and waits for the newest file's shortcut. */
    private fun signInAndPublish(user: String) {
        compose.password(user, user)
        compose.files()
        compose.row("Documents")
        compose.waitUntil(Flows.WAIT) { fileShortcuts().isNotEmpty() }
    }

    /** The file's shortcuts on the home screen: each one's name, and
     *  whether it works. */
    private fun pins() = HomeScreen.pins("file:").map { it.shortLabel.toString() to it.isEnabled }.sortedBy { it.first }

    /**
     * The newest file's shortcut dragged onto the home screen: its name is
     * gone from there at a sign-out, stays away from another account and
     * after that one's wipe, and is back, opening the file, with its own
     * account. What the launcher shows is looked at, not only what Android
     * holds. Pinned Notes shortcuts are left alone.
     */
    @Test
    fun aFileOnTheHomeScreenKeepsItsNameOnlyForItsAccount() {
        HomeScreen.fresh("file:")
        // The launcher's start names no stand-in: the server is the one
        // kept, as in the released app.
        ServerChoice.choose(context, Device.origin)
        val name = "Plan for May.txt"
        // The newest file, with words of its own to look for once it opens.
        val made = Device.web("PUT", "/api/v1/files/content?path=/Plan%20for%20May.txt", "Paint the shed")
        assertEquals(made.second, 200, made.first)
        try {
            Device.launch().use {
                signInAndPublish("demo")
                HomeScreen.pin(fileShortcuts().single())
                assertEquals(listOf(name to true), pins())
            }
            HomeScreen.icon(name) ?: throw AssertionError("the file's name on the home screen: ${HomeScreen.seen()}")
            Device.shot("pin-signed-in")

            Device.launch().use {
                compose.files()
                signOut()
                compose.waitUntil(Flows.WAIT) { pins() == listOf("File" to false) }
            }
            HomeScreen.icon("File") ?: throw AssertionError("the plain name: ${HomeScreen.seen()}")
            Device.shot("pin-signed-out")
            assertNull("the file's name after the sign-out", HomeScreen.icon(name))

            // Another account with the very same file: the first one's
            // shortcut stays plain; its own is wiped with the device.
            Device.launch().use {
                signInAndPublish("wipe")
                assertEquals(listOf("File" to false), pins())
                HomeScreen.pin(fileShortcuts().single())
                assertEquals(listOf("File" to false, name to true), pins())
            }
            Device.wipeStandin()
            Device.launch().use {
                compose.until("login")
                compose.waitUntil(Flows.WAIT) { pins() == listOf("File" to false, "File" to false) }
            }
            assertTrue("a path left after the wipe", HomeScreen.pins("file:").any { it.intent.getStringExtra(AppShortcuts.EXTRA_PATH) == null })
            assertNull("the file's name after the wipe", HomeScreen.icon(name))

            // The wipe took the kept server too: the next person types it
            // again, and the launcher's start then finds it.
            assertNull("the server after the wipe", ServerChoice.chosen(context))
            ServerChoice.choose(context, Device.origin)
            Device.launch().use {
                signInAndPublish("demo")
                compose.waitUntil(Flows.WAIT) { pins() == listOf("File" to false, name to true) }
            }
            val icon = HomeScreen.icon(name) ?: throw AssertionError("the file's name with its account back: ${HomeScreen.seen()}")
            Device.shot("pin-back")
            HomeScreen.open(icon)
            // Waited for through the test's clock, which the app's frames
            // run on.
            compose.until("text-viewer-text")
            compose.waitUntilAtLeastOneExists(hasText("Paint the shed", substring = true), Flows.WAIT)
            Device.shot("pin-opened")
        } finally {
            Device.shot("pin-end")
            context.getSharedPreferences("server", android.content.Context.MODE_PRIVATE).edit().clear().commit()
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

        // Upload files: what is picked (a stand-in's) is a transfer at
        // once (whether it is sent yet depends on the device's network).
        val picked = File(context.filesDir, "Held icon.txt").apply { writeText("Picked from the icon's menu.\n") }
        TestSeams.pickFiles = { listOf(Uri.fromFile(picked)) }
        Device.launchAction(AppShortcuts.UPLOAD_FILES).use {
            compose.files()
            compose.until("transfers-open")
            Device.shot("shortcut-upload")
        }
        TestSeams.pickFiles = null

        // Upload photos: the system's own picker comes up over Hearth.
        Device.launchAction(AppShortcuts.UPLOAD_PHOTOS).use {
            val device = androidx.test.uiautomator.UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
            compose.waitUntil(Flows.WAIT) { device.currentPackageName.orEmpty().contains("documentsui") }
            Device.shot("shortcut-photos")
            device.pressBack()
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
        // PDF screen over everything) and its first page is drawn. (The
        // stand-in's Contract.pdf is no PDF inside: only a few of its
        // files have real contents.)
        Device.launchAction(AppShortcuts.OPEN_FILE, "/Documents/Harbour form.pdf").use {
            compose.until("pdf-page-0")
            compose.waitUntil(Flows.WAIT) { Timings.last(FIRST_PAGE) != null }
            Device.shot("shortcut-file")
        }
    }
}
