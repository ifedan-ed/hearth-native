package com.danvics.hearth

import android.content.Intent
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextReplacement
import androidx.core.content.FileProvider
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.Flows.backIfShown
import com.danvics.hearth.app.MainActivity
import com.danvics.hearth.Flows.files
import com.danvics.hearth.Flows.openRow
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.row
import com.danvics.hearth.Flows.until
import com.danvics.hearth.Flows.webPage
import java.io.File
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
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

    /** A document another app hands over: a content URI of this app's own
     *  provider, opened with ACTION_VIEW as any app opens a file. Started
     *  from the running activity, so the singleTask one takes it in
     *  onNewIntent: started from the test's own context (a new task), it
     *  opened a second copy, and the test's activity never closed. */
    private fun handOver(scenario: ActivityScenario<MainActivity>, name: String, text: String) {
        val dir = File(context.cacheDir, "camera").apply { mkdirs() }
        val f = File(dir, name).apply { writeText(text) }
        val uri = FileProvider.getUriForFile(context, context.packageName + ".camera", f)
        val view = Intent(Intent.ACTION_VIEW)
            .setDataAndType(uri, "application/vnd.openxmlformats-officedocument.wordprocessingml.document")
            .setPackage(context.packageName)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        scenario.onActivity { it.startActivity(view) }
    }

    /** The stand-in's file with Hearth's [id], as the web sees it. */
    private fun item(id: Long): JSONObject {
        val c = java.net.URL("${Device.origin}/api/v1/files/by-id/$id").openConnection() as java.net.HttpURLConnection
        c.setRequestProperty("Authorization", "Bearer s-demo")
        return c.inputStream.use { JSONObject(it.reader().readText()) }.also { c.disconnect() }
    }

    @Test
    fun newDocumentsAndOneFromAnotherAppOpenInTheirEditors() {
        Device.launch().use { scenario ->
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
            // The stand-in's first new file after a reset is 100001.
            compose.webPage("/office/100001")
            Device.shot("office-new-opened")
            assertEquals("/Documents/Plan.docx", item(100001).getString("path"))
            compose.backIfShown()

            // From another app: the folder to pick, then Office.
            handOver(scenario, "Minutes.docx", "minutes")
            compose.until("office-import-open")
            compose.waitUntilAtLeastOneExists(hasText("Minutes.docx"), 10_000)
            compose.onNodeWithTag("office-import-change").performClick()
            compose.until("pick:Documents")
            compose.onNodeWithTag("pick:Documents").performClick()
            compose.onNodeWithTag("picker-ok").performClick()
            compose.until("office-import-open")
            Device.shot("office-import")
            compose.onNodeWithTag("office-import-open").performClick()
            compose.webPage("/office/100002")
            Device.shot("office-import-opened")
            assertEquals("/Documents/Minutes.docx", item(100002).getString("path"))
            // An edit in the editor saves to that file on Hearth.
            Flows.inPage(scenario, "/office/100002",
                "document.getElementById('doc').value='minutes, edited';document.getElementById('save').click();true")
            val until = System.currentTimeMillis() + 10_000
            while (item(100002).getLong("size") != "minutes, edited".length.toLong()) {
                check(System.currentTimeMillis() < until) { "the editor's save did not reach Hearth" }
                Thread.sleep(200)
            }
            compose.backIfShown()

            // The same name again goes beside it, into the folder used last.
            handOver(scenario, "Minutes.docx", "again")
            compose.until("office-import-open")
            compose.waitUntilAtLeastOneExists(hasText("Documents"), 10_000)
            compose.onNodeWithTag("office-import-open").performClick()
            compose.webPage("/office/100003")
            assertEquals("/Documents/Minutes (2).docx", item(100003).getString("path"))
            compose.backIfShown()
            compose.row("Minutes (2).docx")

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
            compose.webPage("/typst/100004?edit=1")
            Device.shot("typst-opened")
            compose.backIfShown()
            compose.row("Letter.typ")
            Device.shot("office-end")
        }
    }
}
