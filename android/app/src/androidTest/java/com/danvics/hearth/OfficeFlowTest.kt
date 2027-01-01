package com.danvics.hearth

import android.app.UiAutomation
import android.content.Intent
import android.provider.Settings
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.text.TextLayoutResult
import androidx.core.content.FileProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.runner.lifecycle.ActivityLifecycleMonitorRegistry
import androidx.test.runner.lifecycle.Stage
import androidx.test.uiautomator.UiDevice
import com.danvics.hearth.Flows.backIfShown
import com.danvics.hearth.Flows.files
import com.danvics.hearth.Flows.openRow
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.row
import com.danvics.hearth.Flows.until
import com.danvics.hearth.Flows.officeContent
import com.danvics.hearth.Flows.webContent
import com.danvics.hearth.Flows.webPage
import com.danvics.hearth.app.MainActivity
import java.io.File
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Office around its editor: New's document made in the folder shown and
 * opened in Office; a document another app opens with Hearth (ACTION_VIEW
 * of a content URI, as Mail or Files send it) taken into the folder the
 * person picks, opened in Office, and the editor's save landing on that
 * file on Hearth (the stand-in's editor page saves as the engine does);
 * New Typst document from a letter, opened in the Typst editor.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class OfficeFlowTest {
    @get:Rule val compose = createEmptyComposeRule()
    /** Where the handed-over documents go: deep enough to wrap. */
    private val deep = "/Documents/Projects/2026/Quarterly reports"
    private val context get() = InstrumentationRegistry.getInstrumentation().targetContext

    @Before fun clean() {
        Device.signedOut()
        Device.resetStandin()
        // The folder offered for a handed-over document starts at My files.
        context.getSharedPreferences("office", 0).edit().clear().commit()
    }

    @After fun reset() = Device.resetStandin()

    /** Opens New (the round button on phones, Files' own on tablets). */
    private fun openNew() {
        val tag = if (compose.onAllNodes(hasTestTag("new"), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()) "new" else "plus"
        compose.onNodeWithTag(tag, useUnmergedTree = true).performClick()
    }

    /** A document another app hands over, as another app does: a content
     *  URI of this app's own provider, opened with ACTION_VIEW in a new
     *  task from outside the activity. The running singleTask activity
     *  takes it (onNewIntent, checked by [oneActivityTookIt]). */
    private fun handOver(name: String, text: String) {
        val dir = File(context.cacheDir, "camera").apply { mkdirs() }
        val f = File(dir, name).apply { writeText(text) }
        val uri = FileProvider.getUriForFile(context, context.packageName + ".camera", f)
        val view = Intent(Intent.ACTION_VIEW)
            .setDataAndType(uri, "application/vnd.openxmlformats-officedocument.wordprocessingml.document")
            .setPackage(context.packageName)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
        context.startActivity(view)
    }

    /** One Hearth activity, the one the test started, and it took the
     *  hand-over in onNewIntent (its intent is now the VIEW). */
    private fun oneActivityTookIt(main: MainActivity) {
        InstrumentationRegistry.getInstrumentation().runOnMainSync {
            val resumed = ActivityLifecycleMonitorRegistry.getInstance().getActivitiesInStage(Stage.RESUMED)
            assertEquals(listOf(main), resumed.toList())
            assertEquals(Intent.ACTION_VIEW, main.intent.action)
        }
    }

    /** The stand-in's answer to a call of Hearth's API, as the demo account. */
    private fun call(method: String, path: String, body: String? = null): java.net.HttpURLConnection {
        val c = java.net.URL("${Device.origin}/api/v1$path").openConnection() as java.net.HttpURLConnection
        c.requestMethod = method
        c.setRequestProperty("Authorization", "Bearer s-demo")
        if (body != null) {
            c.doOutput = true
            c.setRequestProperty("Content-Type", "application/json")
            c.outputStream.use { it.write(body.toByteArray()) }
        }
        return c
    }

    /** A folder made on the stand-in, as another device would. */
    private fun folder(path: String) {
        val c = call("POST", "/files/folder", JSONObject().put("path", path).toString())
        check(c.responseCode == 201) { "folder $path: ${c.responseCode}" }
        c.disconnect()
    }

    /** The id Hearth gave the file at [path], once it is there (a new
     *  document is made a moment before its editor opens). */
    private fun idOf(path: String): Long {
        val until = System.currentTimeMillis() + Flows.WAIT
        while (true) {
            val c = call("GET", "/files/stat?path=" + java.net.URLEncoder.encode(path, "UTF-8").replace("+", "%20"))
            if (c.responseCode == 200) return c.inputStream.use { JSONObject(it.reader().readText()) }.getLong("id").also { c.disconnect() }
            c.disconnect()
            // An import that failed says so at once: no waiting it out.
            check(compose.onAllNodes(hasTestTag("office-error"), useUnmergedTree = true).fetchSemanticsNodes().isEmpty()) {
                "$path: the app shows an error: " + said()
            }
            if (System.currentTimeMillis() > until) {
                // What the app shows instead: its error, or still busy.
                Device.shot("office-not-made")
                val shown = listOf("office-error", "office-busy", "office-import-open", "office-create", "typst-create")
                    .filter { compose.onAllNodes(hasTestTag(it), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }
                error("$path was not made (shown: $shown)")
            }
            Thread.sleep(100)
        }
    }

    /** How long a hand-over took, from the tap on Open to the file on
     *  Hearth, in the budgets beside the shots (measured, not judged
     *  here: the stat is asked every 100 ms, so to within that). */
    private fun imported(name: String, tapped: Long) =
        Device.record(name, (System.nanoTime() - tapped) / 1e6)

    /** The text of the Office dialogs' error, if one shows. */
    private fun said(): String = compose.onAllNodes(hasTestTag("office-error"), useUnmergedTree = true).fetchSemanticsNodes()
        .flatMap { it.config.getOrElse(SemanticsProperties.Text) { emptyList() } }.joinToString()

    /** The stand-in's file with Hearth's [id], as the web sees it. */
    private fun item(id: Long): JSONObject {
        val c = call("GET", "/files/by-id/$id")
        return c.inputStream.use { JSONObject(it.reader().readText()) }.also { c.disconnect() }
    }

    /** Open in Hearth's destination: the whole of [deep], every folder on
     *  the way, its text laid out without overflow; Change beside it or
     *  below. */
    private fun destinationShownWhole() {
        val where = compose.onNodeWithTag("office-import-folder", useUnmergedTree = true)
        where.assertTextEquals("Documents › Projects › 2026 › Quarterly reports")
        val laid = mutableListOf<TextLayoutResult>()
        where.fetchSemanticsNode().config[SemanticsActions.GetTextLayoutResult].action?.invoke(laid)
        assertFalse("the destination is cut short", laid.single().hasVisualOverflow)
        compose.onNodeWithTag("office-import-change", useUnmergedTree = true).assertIsDisplayed()
    }

    /** Turn the device and back with a save still waiting in the page.
     *  A reload restores the path but loses both the draft and the Promise. */
    private fun turnWhileSaving(checkPage: () -> Unit) {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val device = UiDevice.getInstance(instrumentation)
        val rotation = device.displayRotation
        val auto = Settings.System.getInt(context.contentResolver, Settings.System.ACCELEROMETER_ROTATION, 0)
        val before = context.resources.configuration.orientation
        try {
            check(instrumentation.uiAutomation.setRotation((rotation + 1) % 4))
            compose.waitUntil(Flows.WAIT) { context.resources.configuration.orientation != before }
            compose.until("office-close-cancel")
            checkPage()
        } finally {
            try {
                check(instrumentation.uiAutomation.setRotation(rotation))
                compose.waitUntil(Flows.WAIT) { context.resources.configuration.orientation == before }
            } finally {
                if (auto != 0) instrumentation.uiAutomation.setRotation(UiAutomation.ROTATION_UNFREEZE)
            }
        }
        compose.until("office-close-cancel")
        checkPage()
    }

    @Test
    fun newDocumentsAndOneFromAnotherAppOpenInTheirEditors() {
        Device.withNewIntents { scenario ->
            lateinit var main: MainActivity
            scenario.onActivity { main = it }
            // A destination deep enough to wrap at the largest text.
            for (p in listOf("/Documents/Projects", "/Documents/Projects/2026", deep)) folder(p)
            compose.password("demo", "demo")
            compose.files()
            // Into Documents: New makes the document in the folder shown.
            compose.openRow("Documents")
            compose.row("Contract.pdf")
            openNew()
            compose.until("new-document")
            Device.shot("office-new-sheet")
            compose.onNodeWithTag("new-document", useUnmergedTree = true).performClick()
            compose.until("office-name")
            compose.onNodeWithTag("office-name").performTextReplacement("Plan")
            compose.waitUntilAtLeastOneExists(hasText("Plan.docx"), 10_000)
            // The shared template is offered beside Blank.
            compose.until("office-template:Letter")
            Device.shot("office-new-document")
            compose.onNodeWithTag("office-create").performClick()
            val plan = "/office/${idOf("/Documents/Plan.docx")}"
            compose.officeContent(scenario, plan, "Plan.docx", "document made by the stand-in\n")
            Device.shot("office-new-opened")

            // Hold the first save. Its late success cannot dismiss the second
            // attempt, which failed. The third one, Retry, can leave.
            Flows.inPage(scenario, plan, """
                let release;
                window.closeCalls = 0;
                window.hearthOfficeClose = () => {
                    if (++window.closeCalls === 1) return new Promise(resolve => { release = resolve })
                    if (window.closeCalls === 2) { release(true); return Promise.resolve(false) }
                    return Promise.resolve(true)
                }
                document.getElementById('doc').value = 'still here'; true
            """.trimIndent())
            compose.backIfShown()
            compose.until("office-close-cancel")
            turnWhileSaving {
                assertEquals("true", Flows.inPage(scenario, plan,
                    "window.closeCalls === 1 && document.getElementById('doc').value === 'still here'"))
            }
            compose.onNodeWithTag("office-close-cancel").performClick()
            compose.waitUntil(Flows.WAIT) { compose.onAllNodes(hasTestTag("office-close-cancel")).fetchSemanticsNodes().isEmpty() }
            scenario.onActivity { it.onBackPressedDispatcher.onBackPressed() }
            compose.until("office-close-retry")
            assertEquals("true", Flows.inPage(scenario, plan, "window.closeCalls === 2 && document.getElementById('doc').value === 'still here'"))
            compose.onNodeWithTag("office-close-retry").performClick()
            compose.waitUntil(Flows.WAIT) { compose.onAllNodes(hasTestTag("web-page")).fetchSemanticsNodes().isEmpty() }

            // From another app: the folder to pick, then Office.
            handOver("Minutes.docx", "minutes")
            compose.until("office-import-open")
            oneActivityTookIt(main)
            compose.waitUntilAtLeastOneExists(hasText("Minutes.docx"), 10_000)
            compose.onNodeWithTag("office-import-change").performClick()
            for (step in deep.removePrefix("/").split('/')) {
                compose.until("pick:$step")
                compose.onNodeWithTag("pick:$step").performClick()
            }
            compose.onNodeWithTag("picker-ok").performClick()
            compose.until("office-import-open")
            // The whole destination, never cut short, and Change still there.
            destinationShownWhole()
            Device.shot("office-import")
            val tapped = System.nanoTime()
            compose.onNodeWithTag("office-import-open").performClick()
            val minutes = idOf("$deep/Minutes.docx")
            imported("office-import", tapped)
            compose.officeContent(scenario, "/office/$minutes", "Minutes.docx", "minutes")
            Device.shot("office-import-opened")
            // An edit in the editor saves to that file on Hearth.
            Flows.inPage(scenario, "/office/$minutes",
                "document.getElementById('doc').value='minutes, edited';document.getElementById('save').click();true")
            val until = System.currentTimeMillis() + 10_000
            while (item(minutes).getLong("size") != "minutes, edited".length.toLong()) {
                check(System.currentTimeMillis() < until) { "the editor's save did not reach Hearth" }
                Thread.sleep(200)
            }
            compose.backIfShown()

            // The same name again goes beside it, into the folder used last.
            handOver("Minutes.docx", "again")
            compose.until("office-import-open")
            oneActivityTookIt(main)
            destinationShownWhole()
            val again = System.nanoTime()
            compose.onNodeWithTag("office-import-open").performClick()
            val second = idOf("$deep/Minutes (2).docx")
            imported("office-import-again", again)
            compose.officeContent(scenario, "/office/$second", "Minutes (2).docx", "again")

            // A link opened over the editor closes it at once, but never
            // past a save that failed: the editor stays, and the link
            // goes ahead when Retry has saved.
            Flows.inPage(scenario, "/office/$second", """
                window.closeCalls = 0;
                window.hearthOfficeClose = () => Promise.resolve(++window.closeCalls > 1); true
            """.trimIndent())
            main.startActivity(Intent(Intent.ACTION_VIEW, android.net.Uri.parse(Device.origin + "/files/all/Documents"))
                .setClass(main, MainActivity::class.java)
                .putExtra(com.danvics.hearth.app.LaunchOrigin.EXTRA, Device.origin))
            compose.until("office-close-retry")
            compose.webPage("/office/$second")
            Device.shot("office-link-waits")
            compose.onNodeWithTag("office-close-retry").performClick()
            compose.waitUntil(Flows.WAIT) { compose.onAllNodes(hasTestTag("web-page")).fetchSemanticsNodes().isEmpty() }
            compose.row("Plan.docx")

            // New Typst document: a letter, opened in the Typst editor
            // at its own address, straight in the editor.
            openNew()
            compose.until("new-typst")
            compose.onNodeWithTag("new-typst", useUnmergedTree = true).performClick()
            compose.until("typst-template:LETTER")
            compose.onNodeWithTag("typst-template:LETTER").performClick()
            compose.waitUntilAtLeastOneExists(hasText("Letter.typ"), 10_000)
            Device.shot("typst-new")
            compose.onNodeWithTag("typst-create").performClick()
            // Its address as the web view loaded it, ?edit=1 included: the
            // editor, not the pages.
            compose.webContent(scenario, "/typst/${idOf("/Documents/Letter.typ")}?edit=1")
            Device.shot("typst-opened")
            compose.backIfShown()
            compose.row("Letter.typ")
            Device.shot("office-end")
        }
    }
}
