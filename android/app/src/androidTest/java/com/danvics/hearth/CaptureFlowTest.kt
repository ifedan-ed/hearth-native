package com.danvics.hearth

import android.Manifest
import android.content.ClipData
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Color
import android.net.Uri
import android.os.Bundle
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.ComposeTestRule
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeRight
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.Flows.WAIT
import com.danvics.hearth.Flows.files
import com.danvics.hearth.Flows.toAllNotes
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.until
import com.danvics.hearth.core.NoteScopeArg
import com.danvics.hearth.files.TestSeams
import com.danvics.hearth.notes.CaptureActivity
import java.io.ByteArrayOutputStream
import java.io.File
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Quick capture and the share sheet, signed in as demo against the
 * stand-in: Notes' Quick capture with words and a picture (a stand-in for
 * the photo picker), offline, landing in Notes at once; a voice note
 * recorded; a link whose page gives the note its title; a capture filed
 * out of Quick Notes with one swipe. The share sheet over another app:
 * words and a link start on Note; one photo and five (two of one name)
 * start on Files and arrive on Hearth, the five in a folder picked; two
 * photos to a Note show two pictures and both reach the page on Hearth.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class CaptureFlowTest {
    @get:Rule val compose = createEmptyComposeRule()

    private val context get() = InstrumentationRegistry.getInstrumentation().targetContext

    @Before fun clean() {
        Device.signedOut()
        Device.resetStandin()
        InstrumentationRegistry.getInstrumentation().uiAutomation
            .grantRuntimePermission(context.packageName, Manifest.permission.RECORD_AUDIO)
    }

    @After fun seams() {
        TestSeams.pickPictures = null
        Device.network(true)
        Device.resetStandin()
    }

    /** A photo as the picker hands it: a small JPEG in the app's cache. */
    private fun photo(): List<Uri> {
        val dir = File(context.cacheDir, "capture-test").apply { mkdirs() }
        val f = File(dir, "Hall cupboard.jpg")
        val b = Bitmap.createBitmap(320, 240, Bitmap.Config.ARGB_8888).apply { eraseColor(Color.rgb(196, 140, 90)) }
        f.outputStream().use { b.compress(Bitmap.CompressFormat.JPEG, 85, it) }
        return listOf(Uri.fromFile(f))
    }

    /** Files' New (the round button on phones, Files' own on tablets)
     *  and its Quick capture. */
    private fun ComposeTestRule.openCaptureFromNew() {
        files()
        waitUntil(WAIT) { listOf("new", "plus").any { onAllNodes(hasTestTag(it), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() } }
        val tag = if (onAllNodes(hasTestTag("new"), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()) "new" else "plus"
        onNodeWithTag(tag, useUnmergedTree = true).performClick()
        until("new-capture")
        onNodeWithTag("new-capture").performClick()
        until("capture-sheet")
        standsStill("capture-save")
    }

    /** Waits until [tag] has not moved for half a second: the sheet slides
     *  up with the keyboard, and a tap in the midst of it misses. */
    private fun ComposeTestRule.standsStill(tag: String) {
        var at: androidx.compose.ui.geometry.Offset? = null
        var since = 0L
        waitUntil(WAIT) {
            val now = onNodeWithTag(tag).fetchSemanticsNode().positionInWindow
            if (now != at) {
                at = now
                since = System.currentTimeMillis()
            }
            System.currentTimeMillis() - since >= 500
        }
    }

    /** Notes' Quick capture (in Notes' bar). */
    private fun ComposeTestRule.openCapture() {
        toAllNotes()
        until("notes-capture")
        onNodeWithTag("notes-capture").performClick()
        until("capture-sheet")
        standsStill("capture-save")
    }

    /** A file of another app's named [name], with [bytes] ([OtherAppFiles]);
     *  null: a pipe, read until [fill] gives it its bytes. */
    private fun another(name: String, bytes: ByteArray?): Uri {
        val uri = Uri.parse("content://com.danvics.hearth.test.files/${System.nanoTime()}/$name")
        if (bytes == null) context.contentResolver.call(uri, "pipe", uri.path, null) else fill(uri, bytes, "put")
        return uri
    }

    private fun fill(uri: Uri, bytes: ByteArray, how: String = "fill") {
        context.contentResolver.call(uri, how, uri.path, Bundle().apply { putByteArray(OtherAppFiles.BYTES, bytes) })
    }

    /** [n] photos as another app shares them: small JPEGs of their own
     *  colours (the first two of one name, as edited photos are). */
    private fun photos(n: Int): ArrayList<Uri> = ArrayList((1..n).map { i ->
        val b = Bitmap.createBitmap(64, 48, Bitmap.Config.ARGB_8888).apply { eraseColor(Color.rgb(40 * i, 120, 200 - 30 * i)) }
        val jpeg = ByteArrayOutputStream().also { b.compress(Bitmap.CompressFormat.JPEG, 85, it) }.toByteArray()
        another(if (i <= 2) "FullSizeRender.jpg" else "IMG_000$i.jpg", jpeg)
    })

    /** The share sheet over [uris], as Photos or a gallery sends them. */
    private fun shareIntent(uris: ArrayList<Uri>): Intent =
        Intent(context, CaptureActivity::class.java).setType("image/jpeg").apply {
            if (uris.size == 1) {
                action = Intent.ACTION_SEND
                putExtra(Intent.EXTRA_STREAM, uris[0])
            } else {
                action = Intent.ACTION_SEND_MULTIPLE
                putParcelableArrayListExtra(Intent.EXTRA_STREAM, uris)
            }
        }

    /** The names in a folder on Hearth (the stand-in's list). */
    private fun listed(dir: String): Set<String> {
        val body = Device.web("GET", "/api/v1/files/list?path=" + Uri.encode(dir)).second
        val kids = org.json.JSONObject(body).optJSONArray("children") ?: return emptySet()
        return (0 until kids.length()).map { kids.getJSONObject(it).getString("name") }.toSet()
    }

    /** The pictures on the page titled [title] on Hearth (its image nodes). */
    private fun picturesOnHearth(title: String): Int {
        val hits = org.json.JSONObject(Device.web("GET", "/api/v1/notes/search?q=" + Uri.encode(title)).second).optJSONArray("pages") ?: return -1
        val id = (0 until hits.length()).map { hits.getJSONObject(it) }.firstOrNull { it.optString("title") == title }?.getString("id") ?: return -1
        val doc = org.json.JSONObject(Device.web("GET", "/api/v1/notes/pages/$id").second).opt("doc")
        fun count(node: Any?): Int = when (node) {
            is org.json.JSONObject -> (if (node.optString("type") == "image") 1 else 0) + count(node.opt("content"))
            is org.json.JSONArray -> (0 until node.length()).sumOf { count(node.get(it)) }
            else -> 0
        }
        return count(doc)
    }

    /** The note [title] in the list shown, waited for (scrolled to). */
    private fun ComposeTestRule.note(title: String, wait: Long = WAIT) {
        val core = Device.services().hearth
        val tag = hasTestTag("note:$title")
        try {
            waitUntil(wait) {
                if (onAllNodes(tag).fetchSemanticsNodes().isNotEmpty()) return@waitUntil true
                // A captured link starts with its host as the title. Do not keep
                // scrolling the list end to end while the title is still pending.
                val rows = core.notesList(NoteScopeArg.All, 100u, 0u, System.currentTimeMillis(), 0)
                if (rows.any { it.title == title }) runCatching { onNodeWithTag("notes-rows").performScrollToNode(tag) }
                false
            }
        } catch (e: ComposeTimeoutException) {
            val rows = core.notesList(NoteScopeArg.All, 100u, 0u, System.currentTimeMillis(), 0)
            val link = rows.firstOrNull { it.snippet.contains("/standin/link") }
            val listed = rows.any { it.title == title }
            val pending = link?.id?.startsWith("local-")
            Device.shot("failed-capture-list")
            throw AssertionError(
                "Capture missing in UI, rows=${rows.size}, title on device=$listed, link on device=${link != null}, link pending=$pending",
                e,
            )
        }
        onNodeWithTag("note:$title").assertIsDisplayed()
    }

    private fun ComposeTestRule.allNotes() {
        toAllNotes()
        // A tablet's folders pane beside the list: All Notes chosen there.
        if (onAllNodes(hasTestTag("folder:all")).fetchSemanticsNodes().isNotEmpty()) {
            onNodeWithTag("folder:all").performClick()
        }
    }

    @Test
    fun capturesLandInQuickNotes() {
        TestSeams.pickPictures = ::photo
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")

            // Words and a picture, offline: the note is there at once.
            Device.network(false)
            compose.openCapture()
            Device.shot("capture-sheet")
            compose.onNodeWithTag("capture-text").assertIsFocused().performTextInput("Measure the hall cupboard\nWidth and depth")
            compose.onNodeWithTag("capture-photos").performClick()
            compose.until("capture-picture")
            compose.waitForIdle()
            Device.shot("capture-filled")
            compose.onNodeWithTag("capture-save").performClick()
            compose.allNotes()
            compose.note("Measure the hall cupboard")
            Device.shot("capture-offline-listed")
            Device.network(true)

            // A voice note.
            compose.openCapture()
            compose.onNodeWithTag("capture-record").performClick()
            compose.until("capture-timer")
            Thread.sleep(1500)
            Device.shot("capture-recording")
            compose.onNodeWithTag("capture-stop").performClick()
            compose.until("capture-voice-remove")
            Device.shot("capture-voice")
            compose.onNodeWithTag("capture-save").performClick()

            // A link, from Files' New: its page's title becomes the note's.
            compose.openCaptureFromNew()
            val link = "${Device.origin}/standin/link"
            compose.onNodeWithTag("capture-text").performTextInput(link)
            compose.onNodeWithTag("capture-text").assertTextEquals(link)
            compose.onNodeWithTag("capture-save").assertIsEnabled()
            compose.standsStill("capture-save")
            compose.onNodeWithTag("capture-save").performClick()
            compose.waitUntil(WAIT) { compose.onAllNodes(hasTestTag("capture-sheet")).fetchSemanticsNodes().isEmpty() }
            compose.allNotes()
            compose.note("Autumn walk in the hills", wait = 30_000)
            compose.waitUntil(WAIT) {
                val rows = Device.services().hearth.notesList(NoteScopeArg.All, 100u, 0u, System.currentTimeMillis(), 0)
                rows.any { it.title.startsWith("Voice note ") && !it.id.startsWith("local-") } &&
                    rows.any { it.title == "Autumn walk in the hills" && !it.id.startsWith("local-") }
            }
            Device.shot("capture-listed")

            // Filed out of Quick Notes with one swipe.
            if (compose.onAllNodes(hasTestTag("notes-folders")).fetchSemanticsNodes().isNotEmpty()) {
                compose.onNodeWithTag("notes-folders").performClick()
            }
            compose.until("folder:Quick Notes")
            Device.shot("capture-folders")
            compose.onNodeWithTag("folder:Quick Notes").performClick()
            compose.note("Measure the hall cupboard")
            Device.shot("capture-inbox")
            compose.onNodeWithTag("swipe:Measure the hall cupboard").performTouchInput { swipeRight() }
            compose.until("move-sheet")
            Device.shot("capture-file")
            compose.onNodeWithTag("move-to:Meetings").performClick()
            compose.waitUntil(WAIT) { compose.onAllNodes(hasTestTag("note:Measure the hall cupboard")).fetchSemanticsNodes().isEmpty() }
            val meetings = Device.services().hearth.notesList(NoteScopeArg.Section(4103), 100u, 0u, System.currentTimeMillis(), 0)
            assertTrue(meetings.any { it.title == "Measure the hall cupboard" })
        }
    }

    @Test
    fun theShareSheetCapturesIntoNotes() {
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
        }
        val share = Intent(context, CaptureActivity::class.java)
            .setAction(Intent.ACTION_SEND)
            .setType("text/plain")
            .putExtra(Intent.EXTRA_SUBJECT, "Bread recipe")
            // A typed title stays; the link's page gives only its picture.
            .putExtra(Intent.EXTRA_TEXT, "${Device.origin}/standin/link")
        ActivityScenario.launch<CaptureActivity>(share).use {
            compose.until("capture-sheet")
            // Words and a link start on Note.
            compose.until("share-choice")
            compose.waitForIdle()
            Device.shot("capture-share")
            compose.onNodeWithTag("capture-save").performClick()
        }
        compose.waitUntil(30_000) {
            Device.services().hearth.notesList(NoteScopeArg.All, 200u, 0u, System.currentTimeMillis(), 0)
                .any { it.title == "Bread recipe" && !it.id.startsWith("local-") }
        }
    }

    @Test
    fun theShareSheetUploadsPhotosToFiles() {
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
        }
        // One photo: Files at the start, My files offered.
        val rootBefore = listed("/")
        ActivityScenario.launch<CaptureActivity>(shareIntent(photos(1))).use {
            compose.until("share-files")
            compose.waitUntil(WAIT) { compose.onAllNodes(hasTestTag("share-item")).fetchSemanticsNodes().size == 1 }
            compose.waitForIdle()
            Device.shot("share-one-photo")
            compose.onNodeWithTag("share-save").performClick()
        }
        compose.waitUntil(60_000) { (listed("/") - rootBefore) == setOf("FullSizeRender.jpg") }
        // The same name again: beside it as "Name (2)", never a conflict.
        ActivityScenario.launch<CaptureActivity>(shareIntent(photos(1))).use {
            compose.until("share-save")
            compose.onNodeWithTag("share-save").performClick()
        }
        compose.waitUntil(60_000) { (listed("/") - rootBefore) == setOf("FullSizeRender.jpg", "FullSizeRender (2).jpg") }
        val conflicts = Device.services().hearth.transfers().filter { it.state == com.danvics.hearth.core.TransferState.CONFLICT }
        assertTrue("a share left a conflict: $conflicts", conflicts.isEmpty())

        // Five, two of one name, into Documents picked in the sheet: five
        // files, the second of the name made free.
        val docsBefore = listed("/Documents")
        ActivityScenario.launch<CaptureActivity>(shareIntent(photos(5))).use {
            compose.until("share-files")
            compose.waitUntil(WAIT) { compose.onAllNodes(hasTestTag("share-item")).fetchSemanticsNodes().size == 5 }
            compose.onNodeWithTag("share-folder-change").performClick()
            compose.until("pick:Documents")
            compose.onNodeWithTag("pick:Documents").performClick()
            compose.until("picker-ok")
            compose.onNodeWithTag("picker-ok").performClick()
            compose.waitUntil(WAIT) { compose.onAllNodes(hasTestTag("share-folder")).fetchSemanticsNodes().isNotEmpty() }
            compose.waitForIdle()
            Device.shot("share-five-photos")
            compose.onNodeWithTag("share-save").performClick()
        }
        compose.waitUntil(90_000) {
            (listed("/Documents") - docsBefore) ==
                setOf("FullSizeRender.jpg", "FullSizeRender (2).jpg", "IMG_0003.jpg", "IMG_0004.jpg", "IMG_0005.jpg")
        }
    }

    /** The phone turned (the activity made anew) while a shared file is
     *  still being read: it is uploaded once, and the sheet closes. It was
     *  dropped as if cancelled. The file is a pipe: its reading lasts until
     *  the test writes to it. */
    @Test
    fun aTurnWhileASharedFileIsReadKeepsTheUpload() {
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
        }
        val before = listed("/")
        val pipe = another("Slow.jpg", null)
        ActivityScenario.launch<CaptureActivity>(shareIntent(arrayListOf(pipe))).use { sheet ->
            compose.until("share-save")
            compose.onNodeWithTag("share-save").performClick()
            compose.until("share-busy")
            sheet.recreate()
            compose.until("share-busy")
            fill(pipe, ByteArray(2048))
            compose.waitUntil(WAIT) { sheet.state == androidx.lifecycle.Lifecycle.State.DESTROYED }
        }
        compose.waitUntil(60_000) { (listed("/") - before) == setOf("Slow.jpg") }
    }

    @Test
    fun twoPhotosSharedToANoteBothArrive() {
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
        }
        ActivityScenario.launch<CaptureActivity>(shareIntent(photos(2))).use {
            compose.until("share-choice-note")
            compose.onNodeWithTag("share-choice-note").performClick()
            compose.until("capture-sheet")
            compose.waitUntil(WAIT) { compose.onAllNodes(hasTestTag("capture-picture")).fetchSemanticsNodes().size == 2 }
            compose.onNodeWithTag("capture-text").performTextInput("Echo")
            compose.waitForIdle()
            Device.shot("share-two-to-note")
            compose.onNodeWithTag("capture-save").performClick()
        }
        compose.waitUntil(60_000) { picturesOnHearth("Echo") == 2 }
    }

    /** An office document shared from another app: one Hearth in the
     *  share sheet (the share target; MainActivity takes only VIEW). */
    @Test
    fun oneHearthInTheShareSheetForAnOfficeDocument() {
        val send = Intent(Intent.ACTION_SEND).setType(DOCX).setPackage(context.packageName)
        val found = context.packageManager.queryIntentActivities(send, 0).map { it.activityInfo.name }
        assertEquals(listOf(CaptureActivity::class.java.name), found)
    }

    /** One office document shared alone: Files offers Open, which brings
     *  it into the folder and opens Hearth on it. */
    @Test
    fun anOfficeDocumentSharedOpensInHearth() {
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
        }
        val uri = another("Minutes.docx", "minutes".toByteArray())
        val share = Intent(context, CaptureActivity::class.java).setAction(Intent.ACTION_SEND).setType(DOCX)
            .putExtra(Intent.EXTRA_STREAM, uri)
        ActivityScenario.launch<CaptureActivity>(share).use {
            compose.until("share-files")
            compose.waitUntilAtLeastOneExists(androidx.compose.ui.test.hasText(context.getString(R.string.open)), WAIT)
            compose.waitUntil(WAIT) { compose.onAllNodes(hasTestTag("share-item")).fetchSemanticsNodes().size == 1 }
            compose.waitForIdle()
            // The sheet's slide in is over before its picture.
            Thread.sleep(800)
            Device.shot("share-office")
            compose.onNodeWithTag("share-save").performClick()
            compose.waitUntil(30_000) { "Minutes.docx" in listed("/") }
            compose.waitUntil(30_000) {
                var front: String? = null
                InstrumentationRegistry.getInstrumentation().runOnMainSync {
                    front = androidx.test.runner.lifecycle.ActivityLifecycleMonitorRegistry.getInstance()
                        .getActivitiesInStage(androidx.test.runner.lifecycle.Stage.RESUMED).firstOrNull()?.javaClass?.name
                }
                front == com.danvics.hearth.app.MainActivity::class.java.name
            }
        }
    }

    private companion object {
        const val DOCX = "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
    }

    /** A picked picture the phone can no longer read (a cloud's, with no
     *  connection) closed the app and lost the words typed. */
    @Test
    fun aPictureThatCannotBeReadLeavesTheCapture() {
        TestSeams.pickPictures = { photo() + Uri.fromFile(File(context.cacheDir, "capture-test/gone.jpg")) }
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
            compose.openCapture()
            compose.onNodeWithTag("capture-text").performTextInput("Measure the hall cupboard")
            compose.onNodeWithTag("capture-photos").performClick()
            compose.until("capture-picture")
            compose.waitForIdle()
            Device.shot("capture-unread")
            compose.onNodeWithTag("capture-text").assertTextEquals("Measure the hall cupboard")
            compose.onNodeWithTag("capture-save").assertIsEnabled()
        }
    }

    /** The phone turned over a share made a Note: the choice, the words
     *  typed and the picture stay. All three were lost. */
    @Test
    fun aTurnKeepsTheNote() {
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
        }
        ActivityScenario.launch<CaptureActivity>(shareIntent(photos(1))).use { sheet ->
            compose.until("share-choice-note")
            compose.onNodeWithTag("share-choice-note").performClick()
            compose.until("capture-picture")
            compose.onNodeWithTag("capture-text").performTextInput("Echo")
            sheet.recreate()
            compose.until("capture-picture")
            compose.onNodeWithTag("capture-text").assertTextEquals("Echo")
        }
    }

    /** Quick capture open while the app's activity is made anew (dark mode
     *  coming on): it stays with its words, and the next one is empty. */
    @Test
    fun quickCaptureStaysWithItsWords() {
        Device.launch().use { app ->
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
            compose.openCapture()
            compose.onNodeWithTag("capture-text").performTextInput("Echo")
            app.recreate()
            compose.until("capture-sheet")
            compose.onNodeWithTag("capture-text").assertTextEquals("Echo")
            compose.onNodeWithTag("capture-cancel").performClick()
            compose.waitUntil(WAIT) { compose.onAllNodes(hasTestTag("capture-sheet")).fetchSemanticsNodes().isEmpty() }
            // Notes still shows the list the first was opened from.
            compose.onNodeWithTag("notes-capture").performClick()
            compose.until("capture-sheet")
            compose.onNodeWithTag("capture-text").assertTextEquals("")
        }
    }

    /** The folder chosen and a Note's words each stay while the other side
     *  shows; the folder too when the phone is turned. */
    @Test
    fun theFolderAndTheNoteAreKept() {
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
        }
        ActivityScenario.launch<CaptureActivity>(shareIntent(photos(1))).use { sheet ->
            compose.until("share-folder-change")
            compose.onNodeWithTag("share-folder-change").performClick()
            compose.until("pick:Documents")
            compose.onNodeWithTag("pick:Documents").performClick()
            compose.until("picker-ok")
            compose.onNodeWithTag("picker-ok").performClick()
            compose.until("share-folder")
            compose.onNodeWithTag("share-folder").assertTextEquals("Documents")
            sheet.recreate()
            compose.until("share-folder")
            compose.onNodeWithTag("share-folder").assertTextEquals("Documents")

            compose.onNodeWithTag("share-choice-note").performClick()
            compose.until("capture-picture")
            compose.onNodeWithTag("capture-text").performTextInput("Echo")
            compose.onNodeWithTag("share-choice-files").performClick()
            compose.until("share-folder")
            compose.onNodeWithTag("share-folder").assertTextEquals("Documents")
            compose.onNodeWithTag("share-choice-note").performClick()
            compose.until("capture-picture")
            compose.onNodeWithTag("capture-text").assertTextEquals("Echo")
            assertEquals(1, compose.onAllNodes(hasTestTag("capture-picture")).fetchSemanticsNodes().size)
        }
    }

    /** A file of the person's on Hearth, as Android's Files app shares it:
     *  taken, and copied into the folder picked. */
    @Test
    fun aHearthFileFromTheFilesAppIsTaken() {
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
        }
        kotlinx.coroutines.runBlocking { Device.services().hearth.refreshFolder("/") }
        val before = listed("/")
        val file = android.provider.DocumentsContract.buildDocumentUri(
            com.danvics.hearth.provider.HearthDocumentsProvider.authority(context), "/Welcome.txt",
        )
        ActivityScenario.launch<CaptureActivity>(shareIntent(arrayListOf(file))).use {
            compose.until("share-item")
            compose.onNodeWithTag("share-save").performClick()
        }
        compose.waitUntil(60_000) { (listed("/") - before) == setOf("Welcome (2).txt") }
    }

    /** A share naming files Hearth keeps to itself, by their path or through
     *  its camera's provider: none is taken, the photo beside them is. */
    @Test
    fun aShareOfHearthsPrivateFilesIsRefused() {
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
        }
        val camera = File(context.cacheDir, "camera").apply { mkdirs() }
        val own = File(camera, "Own.jpg").apply { writeText("own") }
        val provided = androidx.core.content.FileProvider.getUriForFile(context, context.packageName + ".camera", own)
        val withUser = provided.buildUpon().encodedAuthority("0@" + provided.authority).build()
        val share = shareIntent(ArrayList(listOf(Uri.fromFile(own), provided, withUser) + photos(1)))
        ActivityScenario.launch<CaptureActivity>(share).use {
            compose.until("share-item")
            compose.waitForIdle()
            Device.shot("share-own-refused")
            assertEquals(1, compose.onAllNodes(hasTestTag("share-item")).fetchSemanticsNodes().size)
        }
    }

    /** One office document whose app does not let Hearth read it: said,
     *  and the sheet stays; it closed the app. */
    @Test
    fun aDocumentHearthMayNotReadIsSaid() {
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("home")
        }
        val refused = Uri.parse("content://call_log/calls/Letter.docx")
        // Clip data of its own: else Android asks the provider for the
        // permission itself, and refuses the share before Hearth has it.
        val share = shareIntent(arrayListOf(refused)).apply { clipData = ClipData.newPlainText("", "") }
        ActivityScenario.launch<CaptureActivity>(share).use {
            compose.until("share-save")
            compose.onNodeWithTag("share-save").performClick()
            Thread.sleep(2_000)
            Device.shot("share-refused")
            compose.onNodeWithTag("share-save").assertIsEnabled()
        }
    }
}
