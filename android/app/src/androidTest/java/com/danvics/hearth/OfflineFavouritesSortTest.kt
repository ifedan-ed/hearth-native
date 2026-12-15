package com.danvics.hearth

import android.provider.DocumentsContract
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeLeft
import androidx.compose.ui.test.swipeRight
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.Flows.WAIT
import com.danvics.hearth.Flows.backIfShown
import com.danvics.hearth.Flows.files
import com.danvics.hearth.Flows.mark
import com.danvics.hearth.Flows.openRow
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.row
import com.danvics.hearth.Flows.shownRow
import com.danvics.hearth.Flows.until
import com.danvics.hearth.provider.HearthDocumentsProvider
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Keeping files offline, favourites and sorting, through the screens:
 * a file made available offline (its swipe) opens with the network off
 * (airplane mode, the stand-in unreachable) through the documents
 * provider, as Android's viewers read it; a star made in the app reaches
 * the web and one made on the web reaches the app; the sort picked stays
 * when the app starts again. Settings' Offline section removes every
 * download. Against the stand-in, reset first (these change it).
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class OfflineFavouritesSortTest {
    @get:Rule val compose = createEmptyComposeRule()
    private val ctx = InstrumentationRegistry.getInstrumentation().targetContext

    @Before fun clean() {
        Device.resetStandin()
        Device.signedOut()
    }

    @After fun networkBack() {
        Device.airplane(false)
        Device.network(true)
    }

    /** Taps the node tagged [tag] in the unmerged tree (inside a row). */
    private fun tap(tag: String) {
        compose.mark(tag)
        compose.onNodeWithTag(tag, useUnmergedTree = true).performClick()
    }

    private fun place(name: String) {
        compose.mark("place:$name")
        val node = compose.onNodeWithTag("place:$name", useUnmergedTree = true)
        try {
            node.performScrollTo()
        } catch (e: AssertionError) {
            // A tablet's column does not scroll.
        }
        node.performClick()
    }

    private fun swipe(name: String, toEnd: Boolean) {
        compose.shownRow(name)
        compose.onNodeWithTag("swipe:$name").performTouchInput { if (toEnd) swipeRight() else swipeLeft() }
    }

    @Test
    fun keptFileOpensWithTheNetworkOff() {
        Device.launch().use {
            compose.password("demo", "demo")
            compose.files()
            compose.openRow("Documents")
            // Make available offline: a swipe towards the end.
            swipe("Contract.pdf", toEnd = true)
            compose.mark("kept:Contract.pdf")
            Device.shot("offline-kept")
            // A second one through the sheet, then the Offline place lists both.
            compose.shownRow("Letters")
            tap("menu:Letters")
            tap("action:keep")
            compose.mark("kept:Letters")
            compose.shownRow("Contract.pdf")
            compose.onNodeWithTag("menu:Contract.pdf", useUnmergedTree = true).performClick()
            compose.until("item-sheet")
            Device.shot("offline-sheet")
            InstrumentationRegistry.getInstrumentation().sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)

            // The network off: airplane mode, and Hearth unreachable.
            Device.airplane(true)
            Device.network(false)
            // Android's viewers open a file through the documents provider:
            // it reads the kept copy without Hearth.
            val uri = DocumentsContract.buildDocumentUri(HearthDocumentsProvider.authority(ctx), "/Documents/Contract.pdf")
            val bytes = ctx.contentResolver.openFileDescriptor(uri, "r")!!.use { it.statSize }
            assertEquals(230_114L, bytes)
            compose.backIfShown()
            place("Offline")
            compose.row("Contract.pdf")
            compose.row("Letters")
            compose.until("offline")
            Device.shot("offline-place-network-off")
        }
    }

    @Test
    fun starSyncsBothWays() {
        Device.launch().use {
            compose.password("demo", "demo")
            compose.files()
            compose.row("Welcome.txt")
            // Starred in the app (a swipe towards the start): the web has it.
            swipe("Welcome.txt", toEnd = false)
            compose.mark("fav:Welcome.txt")
            compose.waitUntil(WAIT) { Device.web("GET", "/api/v1/files/favourites").second.contains("\"/Welcome.txt\"") }
            Device.shot("favourite-swiped")
            // Starred on the web: the app's Favourites shows it.
            assertEquals(204, Device.web("PUT", "/api/v1/files/favourite", """{"path":"/Budget 2026.xlsx","on":true}""").first)
            place("Favourites")
            compose.row("Budget 2026.xlsx")
            compose.row("Welcome.txt")
            Device.shot("favourites-both")
            // Unstarred on the web: gone from the app's list once read again.
            Device.web("PUT", "/api/v1/files/favourite", """{"path":"/Budget 2026.xlsx","on":false}""")
            place("Recent")
            place("Favourites")
            compose.waitUntil(WAIT) { compose.onAllNodes(hasTestTag("row:Budget 2026.xlsx")).fetchSemanticsNodes().isEmpty() }
            // Unstarred in the app: gone on the web.
            swipe("Welcome.txt", toEnd = false)
            compose.waitUntil(WAIT) { !Device.web("GET", "/api/v1/files/favourites").second.contains("\"/Welcome.txt\"") }
            // ...and gone from Favourites itself, still open (the live walk
            // unstarred a file there and it stayed listed).
            compose.waitUntil(WAIT) { compose.onAllNodes(hasTestTag("row:Welcome.txt")).fetchSemanticsNodes().isEmpty() }
            Device.shot("favourites-unstarred")
        }
    }

    @Test
    fun sortStaysAcrossARestart() {
        Device.launch().use {
            compose.password("demo", "demo")
            compose.files()
            compose.row("Documents")
            tap("sort")
            Device.shot("sort-menu")
            tap("sort:SIZE")
            tap("sort:desc")
            tap("sort:folders")
            InstrumentationRegistry.getInstrumentation().sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
            // Largest first, folders among the files: Photos (182 MB) leads.
            compose.row("Photos")
            Device.shot("sorted-by-size")
        }
        // The app again (a new activity reads the sort the core kept).
        Device.launch().use {
            compose.files()
            compose.row("Photos")
            val first = topRow()
            assertEquals("Photos", first)
            tap("sort")
            compose.mark("sort:SIZE")
            assertTrue(selected("sort:SIZE") && selected("sort:desc") && !selected("sort:folders"))
            // Back to the order Files opens with, for the tests after.
            tap("sort:NAME")
            tap("sort:asc")
            tap("sort:folders")
        }
    }

    @Test
    fun settingsRemovesEveryDownload() {
        Device.launch().use {
            compose.password("demo", "demo")
            compose.files()
            compose.openRow("Documents")
            swipe("Contract.pdf", toEnd = true)
            compose.mark("kept:Contract.pdf")
            compose.onNodeWithTag("account").performClick()
            compose.until("offline-used")
            compose.onNodeWithTag("remove-downloads").performScrollTo()
            Device.shot("settings-offline")
            compose.onNodeWithTag("remove-downloads").performClick()
            tap("remove-downloads-confirm")
            val core = Device.services().hearth
            compose.waitUntil(WAIT) { core.copiesSize().sum() == 0L }
            assertFalse(core.keptItems(com.danvics.hearth.files.FolderRows.BY_NAME).isNotEmpty())
        }
    }

    /** The name of the folder list's first row. */
    private fun topRow(): String {
        val isRow = androidx.compose.ui.test.SemanticsMatcher("a row") {
            it.config.getOrElse(androidx.compose.ui.semantics.SemanticsProperties.TestTag) { "" }.startsWith("row:")
        }
        val rows = compose.onAllNodes(isRow).fetchSemanticsNodes()
        return rows.minBy { it.boundsInRoot.top }.config[androidx.compose.ui.semantics.SemanticsProperties.TestTag].removePrefix("row:")
    }

    private fun selected(tag: String): Boolean =
        compose.onNodeWithTag(tag, useUnmergedTree = true).fetchSemanticsNode().config.getOrElse(androidx.compose.ui.semantics.SemanticsProperties.Selected) { false }
}
