package com.danvics.hearth

import android.net.Uri
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.Flows.WAIT
import com.danvics.hearth.Flows.backIfShown
import com.danvics.hearth.Flows.mark
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.openRow
import com.danvics.hearth.Flows.files
import com.danvics.hearth.Flows.row
import com.danvics.hearth.Flows.shownRow
import com.danvics.hearth.Flows.revealNew
import com.danvics.hearth.Flows.until
import com.danvics.hearth.files.TestSeams
import org.junit.After
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

/**
 * Files' places, search, every item action, New (a folder, an upload
 * through the test seam), the sharing screen and the transfers screen
 * with a conflict, against the stand-in (reset first: these change it).
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class FilesActionsTest {
    @get:Rule val compose = createEmptyComposeRule()

    @Before fun clean() {
        Device.resetStandin()
        Device.signedOut()
    }

    @After fun seams() {
        TestSeams.pickFiles = null
    }

    /** Taps the node tagged [tag], found in the unmerged tree: list items
     *  merge their children's semantics, and the tags inside them (a
     *  row's menu, a share's role) are on those children. An item of New's
     *  menu is pressed by its own action: at the largest text the menu
     *  fills a tablet's height, and a touch sent while it still opened
     *  missed the last ones, the menu staying open. */
    private fun tap(tag: String) {
        compose.mark(tag)
        val node = compose.onNodeWithTag(tag, useUnmergedTree = true)
        if (tag.startsWith("new-")) node.performSemanticsAction(SemanticsActions.OnClick) else node.performClick()
    }

    /** The name box's button, tapped once the box stands still: the
     *  keyboard comes up as the box opens and moves it, and a tap sent
     *  meanwhile can land where the button was. */
    private fun nameOk() {
        var at = Offset.Unspecified
        var since = System.currentTimeMillis()
        compose.waitUntil(WAIT) {
            val now = compose.onNodeWithTag("name-ok").fetchSemanticsNode().positionOnScreen
            if (now != at) {
                at = now
                since = System.currentTimeMillis()
            }
            System.currentTimeMillis() - since > 700
        }
        tap("name-ok")
    }

    /** New: the round button by the pill on a phone (its sheet), Files'
     *  own button on a tablet (its menu). Both offer the same tags. */
    private fun tapNew() {
        compose.revealNew()
        compose.waitUntil(WAIT) {
            listOf("new", "plus").any { compose.onAllNodes(hasTestTag(it), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }
        }
        tap(if (compose.onAllNodes(hasTestTag("new"), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()) "new" else "plus")
    }

    /** Search: the field floating over the pill on a phone, the bar's
     *  button on a tablet. */
    private fun tapSearch() {
        compose.waitUntil(WAIT) {
            listOf("search", "search-anything").any { compose.onAllNodes(hasTestTag(it), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }
        }
        tap(if (compose.onAllNodes(hasTestTag("search"), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()) "search" else "search-anything")
    }

    /** A place's chip: on a phone the chips scroll sideways. */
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

    private fun shown(tag: String) = compose.onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun menu(name: String, action: String) {
        // Wholly in view: at the largest text a row can be half under the
        // list's edge, and the tap on its button then opens nothing.
        compose.shownRow(name)
        tap("menu:$name")
        // The sheet's rows scroll when they do not all fit.
        compose.mark("action:$action")
        compose.onNodeWithTag("action:$action", useUnmergedTree = true).performScrollTo().performClick()
    }

    /** The organisation asks a password of every link: Create link asks for
     *  it first and the link has it. In a folder one may only view there is
     *  no New button; back in one's own folder it is there again. */
    @Test
    fun sharingRules() {
        check(Device.web("POST", "/standin/sharing", """{"linkPassword":true,"viewOnly":"/Documents"}""").first == 204) { "sharing" }
        Device.launch().use {
            compose.password("demo", "demo")
            compose.files()
            menu("Welcome.txt", "sharing")
            compose.waitUntilDoesNotExist(hasTestTag("item-sheet"), WAIT)
            compose.until("sharing")
            // The rules have come once the button asks: until then a link
            // without a password would be refused in Hearth's words.
            compose.waitUntil(WAIT) {
                if (!shown("new-link-password") && !shown("link-0")) runCatching { tap("create-link") }
                shown("new-link-password")
            }
            Device.shot("link-password-asked")
            compose.onNodeWithTag("new-link-password").performTextInput("harbour")
            tap("new-link-ok")
            compose.until("link-0")
            val made = Device.web("GET", "/api/v1/shares/mine").second
            check(made.contains("\"hasPassword\":true")) { "the link has no password: $made" }
            tap("sharing-close")
            // New in one's own folder; none in one only to view.
            tapNew()
            compose.until("new-folder")
            Device.readShell("input keyevent 4")
            compose.waitUntilDoesNotExist(hasTestTag("new-folder"), WAIT)
            compose.openRow("Documents")
            compose.row("Contract.pdf")
            compose.waitUntil(WAIT) { !shown("new") && !shown("plus") }
            Device.shot("view-only-folder")
            compose.backIfShown()
            compose.row("Welcome.txt")
            compose.waitUntil(WAIT) { shown("new") || shown("plus") }
        }
    }

    /** A Markdown file is shown formatted; Edit opens its source, and Done
     *  saves it to Hearth and shows it formatted again. One that may only
     *  be viewed has no Edit. */
    @Test
    fun markdownIsEdited() {
        fun put(path: String, text: String) = check(Device.web("PUT", "/api/v1/files/content?path=$path", text).first < 300) { path }
        put("/Plan.md", "# Harbour\n\nLamps and *ropes*.\n")
        put("/Documents/Rules.md", "# Rules\n")
        check(Device.web("POST", "/standin/sharing", """{"viewOnly":"/Documents"}""").first == 204) { "view only" }
        Device.launch().use {
            compose.password("demo", "demo")
            compose.files()
            compose.openRow("Plan.md")
            compose.until("text-viewer-text")
            compose.waitUntilAtLeastOneExists(hasText("Harbour"), WAIT)
            Device.shot("markdown-shown")
            tap("text-viewer-edit")
            compose.until("text-editor")
            compose.onNodeWithTag("text-editor").performTextReplacement("# Harbour\n\nLamps, ropes and **sails**.\n")
            Device.shot("markdown-source")
            tap("text-editor-done")
            compose.until("text-viewer-edit")
            compose.waitUntil(40_000) {
                Device.web("GET", "/api/v1/files/content?path=/Plan.md").second == "# Harbour\n\nLamps, ropes and **sails**.\n"
            }
            compose.waitUntilAtLeastOneExists(hasText("Lamps, ropes and sails."), WAIT)
            Device.shot("markdown-edited")
            tap("text-viewer-close")
            compose.waitUntilDoesNotExist(hasTestTag("text-viewer"), WAIT)
            compose.openRow("Documents")
            compose.openRow("Rules.md")
            compose.until("text-viewer-text")
            compose.waitUntilAtLeastOneExists(hasText("Rules"), WAIT)
            check(!shown("text-viewer-edit")) { "Edit on a file one may only view" }
            tap("text-viewer-close")
        }
    }

    @Test
    fun placesAndSearch() {
        Device.launch().use {
            compose.password("demo", "demo")
            compose.files()
            compose.row("Documents")
            compose.until("places")
            Device.shot("files-places")
            place("Recent")
            compose.row("IMG_1006.jpg")
            Device.shot("recent")
            place("Favourites")
            compose.row("file 00005.txt")
            Device.shot("favourites")
            place("SharedWithMe")
            compose.row("Trip plans")
            Device.shot("shared-with-you")
            // Not in one's files yet: its details offer Add to My files.
            compose.openRow("Recipes.pdf")
            tap("add-to-my-files")
            Device.shot("shared-added")
            compose.backIfShown()
            tap("tab:SharedByMe")
            Device.shot("shared-by-you")
            tap("tab:Links")
            Device.shot("links")
            place("Offline")
            Device.shot("offline-empty")
            place("MyFiles")
            compose.row("Documents")

            tapSearch()
            compose.onNodeWithTag("search-field").performTextInput("photo")
            compose.row("Photos")
            Device.shot("search")
            tap("search-close")
            compose.row("Welcome.txt")
        }
    }

    @Test
    fun itemActions() {
        Device.launch().use {
            compose.password("demo", "demo")
            compose.files()
            compose.row("Documents")
            compose.openRow("Documents")
            compose.row("Contract.pdf")
            Device.shot("documents")

            // Rename.
            menu("Contract.pdf", "rename")
            compose.until("name-field")
            Device.shot("rename")
            // Type immediately into the initial selection. Keep the extension.
            val name = compose.onNodeWithTag("name-field")
            name.performTextInput("Agreement")
            name.assertTextContains("Agreement.pdf")
            nameOk()
            compose.row("Agreement.pdf")

            // A copy beside the original: the picker opens in the file's
            // own folder and Hearth names the copy.
            menu("Agreement.pdf", "copy")
            compose.until("folder-picker")
            Device.shot("copy")
            tap("picker-ok")
            compose.row("Agreement copy.pdf")
            check(Device.web("GET", "/api/v1/files/stat?path=/Documents/Agreement%20copy.pdf").first == 200) { "the copy is not on Hearth" }

            // Favourite and keep offline: marks on the row.
            menu("Agreement.pdf", "favourite")
            compose.mark("fav:Agreement.pdf")
            menu("Agreement.pdf", "keep")
            compose.mark("kept:Agreement.pdf")
            Device.shot("kept")

            // The menu itself, pictured.
            tap("menu:Agreement.pdf")
            compose.until("action:sharing")
            Device.shot("item-menu")
            tap("action:sharing")
            // The sheet is gone before Sharing is touched (a tap during its
            // exit could land on its scrim).
            compose.waitUntilDoesNotExist(hasTestTag("item-sheet"), WAIT)

            // Sharing: a link, a person with Can edit, then Can view.
            compose.until("sharing")
            tap("create-link")
            compose.until("link-0")
            // Copy link closes the link's menu (it stayed open over the
            // screen: the live walk could not reach the menu's button again).
            tap("link-0-menu")
            tap("copy-link")
            compose.waitUntilDoesNotExist(hasTestTag("copy-link"), WAIT)
            compose.onNodeWithTag("recipient-field").performTextInput("ada")
            tap("recipient:Ada Lovelace")
            compose.until("person-0")
            tap("person-0-role")
            tap("role:edit")
            compose.waitUntilAtLeastOneExists(hasText(InstrumentationRegistry.getInstrumentation().targetContext.getString(R.string.role_edit)), WAIT)
            Device.shot("sharing")
            tap("link-0-menu")
            tap("link-options")
            compose.until("link-password")
            Device.shot("link-options")
            compose.onNodeWithTag("link-end").performTextReplacement("2027-01-31")
            compose.onNodeWithTag("link-label").performTextReplacement("Printer")
            compose.onNodeWithTag("link-limit").performScrollTo().performTextReplacement("5")
            compose.onNodeWithTag("link-hide-download").performScrollTo().performClick()
            Device.shot("link-options-filled")
            tap("link-options-ok")
            compose.waitUntil(WAIT) {
                val made = Device.web("GET", "/api/v1/shares/mine").second
                listOf("\"downloadLimit\":5", "\"hideDownload\":true", "\"label\":\"Printer\"", "2027-01-31").all { it in made }
            }
            // The link's address mailed.
            compose.waitUntilDoesNotExist(hasTestTag("link-password"), WAIT)
            tap("link-0-menu")
            tap("mail-link")
            compose.until("mail-link-to")
            compose.onNodeWithTag("mail-link-to").performTextInput("ada@example.org")
            Device.shot("mail-link")
            tap("mail-link-ok")
            compose.waitUntil(WAIT) { "ada@example.org" in Device.web("GET", "/api/v1/shares/mine").second }
            Device.shot("link-with-options")
            // A second link beside it, deleted again (asked once): the
            // first stays.
            tap("create-link")
            compose.until("link-1")
            tap("link-1-menu")
            tap("delete-link")
            compose.until("delete-link-ok")
            Device.shot("delete-link")
            tap("delete-link-ok")
            compose.waitUntilDoesNotExist(hasTestTag("link-1"), WAIT)
            compose.until("link-0")
            tap("sharing-close")
            compose.row("Agreement.pdf")

            // Move into Letters through the folder picker (it opens where
            // the item is).
            menu("Agreement.pdf", "move")
            compose.until("folder-picker")
            Device.shot("move")
            tap("pick:Letters")
            tap("picker-ok")
            compose.waitUntilDoesNotExist(hasTestTag("row:Agreement.pdf"), WAIT)

            // New folder.
            tapNew()
            Device.shot("new-menu")
            tap("new-folder")
            compose.onNodeWithTag("name-field").performTextInput("Receipts")
            nameOk()
            compose.row("Receipts")

            // Delete it.
            menu("Receipts", "delete")
            compose.until("delete-ok")
            Device.shot("delete")
            tap("delete-ok")
            compose.waitUntilDoesNotExist(hasTestTag("row:Receipts"), WAIT)

            // The trash (a place: the places are offered at the top of
            // Files): the folder just deleted is there and comes back where
            // it was; deleted again, it is deleted for good.
            compose.backIfShown()
            compose.row("Documents")
            place("Trash")
            compose.until("trash:Receipts")
            Device.shot("trash")
            tap("trash:Receipts")
            compose.until("trash-restore")
            Device.shot("trash-sheet")
            tap("trash-restore")
            compose.waitUntilDoesNotExist(hasTestTag("trash:Receipts"), WAIT)
            place("MyFiles")
            compose.openRow("Documents")
            compose.row("Receipts")
            menu("Receipts", "delete")
            compose.until("delete-ok")
            tap("delete-ok")
            compose.waitUntilDoesNotExist(hasTestTag("row:Receipts"), WAIT)
            compose.backIfShown()
            compose.row("Documents")
            place("Trash")
            compose.until("trash:Receipts")
            tap("trash-menu:Receipts")
            tap("trash-delete")
            compose.until("trash-delete-ok")
            Device.shot("trash-delete-forever")
            tap("trash-delete-ok")
            compose.waitUntilDoesNotExist(hasTestTag("trash:Receipts"), WAIT)
            check(!Device.web("GET", "/api/v1/trash").second.contains("Receipts")) { "Receipts is still in Hearth's trash" }
            place("MyFiles")
            compose.openRow("Documents")
            compose.row("Letters")

            // Details (from the sheet) on a phone, beside the list on a tablet.
            menu("Film.mp4", "details")
            compose.until("details")
            Device.shot("details-actions")
            compose.backIfShown()
            Device.screencap("actions")
        }
    }

    @Test
    fun uploadAndAConflict() {
        val ctx = InstrumentationRegistry.getInstrumentation().targetContext
        // In the app's files, not its cache: the sign-in screen that the
        // launch shows first clears the cache of the session before it.
        val file = File(ctx.filesDir, "Notes.txt").apply { writeText("from the phone") }
        TestSeams.pickFiles = { listOf(Uri.fromFile(file)) }
        Device.launch().use {
            compose.password("demo", "demo")
            compose.files()
            compose.row("Documents")
            // An upload into the top folder, sent in the background.
            tapNew()
            tap("new-files")
            compose.waitUntilExactlyOneExists(hasTestTag("row:Notes.txt"), 60_000)
            Device.shot("uploaded")
            // A text file opens in the app's own viewer, its words shown
            // (it went to a chooser of other apps before).
            compose.openRow("Notes.txt")
            compose.until("text-viewer-text")
            compose.waitUntilAtLeastOneExists(hasText("from the phone"), WAIT)
            Device.shot("text-viewer")
            // An ordinary .txt, not one New text file made, has Edit.
            compose.until("text-viewer-edit")
            tap("text-viewer-close")
            compose.waitUntilDoesNotExist(hasTestTag("text-viewer"), WAIT)
            // The same name again: a conflict on the transfers screen.
            file.writeText("again")
            tapNew()
            tap("new-files")
            tap("transfers-open")
            compose.waitUntilExactlyOneExists(hasTestTag("keep-both"), 60_000)
            Device.shot("transfers-conflict")
            tap("keep-both")
            compose.waitUntilDoesNotExist(hasTestTag("keep-both"), 60_000)
            Device.shot("transfers-done")
            tap("transfers-close")
            compose.waitUntilAtLeastOneExists(hasText("Notes (2).txt"), 60_000)
            Device.shot("conflict-copy")
        }
    }
}
