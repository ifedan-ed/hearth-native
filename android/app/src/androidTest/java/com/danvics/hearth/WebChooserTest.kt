package com.danvics.hearth

import android.app.Activity
import android.content.ClipData
import android.content.Intent
import android.net.Uri
import androidx.activity.ComponentActivity
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.danvics.hearth.files.TestSeams
import com.danvics.hearth.links.LeaveAsk
import com.danvics.hearth.links.WebPage
import com.danvics.hearth.links.WebViews
import com.danvics.hearth.links.chosenFiles
import com.danvics.hearth.ui.HearthTheme
import java.io.File
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * A web screen's file inputs (Mail's attachments, an upload on a web
 * page): the files picked reach the page, one or several, and a picker
 * closed without a choice gives the page none.
 */
@RunWith(AndroidJUnit4::class)
class WebChooserTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()

    @After fun clear() {
        TestSeams.pickFiles = null
    }

    private val a = Uri.parse("content://example/a.pdf")
    private val b = Uri.parse("content://example/b.jpg")

    @Test
    fun severalPickedComeInTheClipData() {
        val data = Intent().apply { clipData = ClipData.newRawUri("", a).also { it.addItem(ClipData.Item(b)) } }
        assertArrayEquals(arrayOf(a, b), chosenFiles(Activity.RESULT_OK, data))
    }

    @Test
    fun onePickedComesInTheData() {
        assertArrayEquals(arrayOf(a), chosenFiles(Activity.RESULT_OK, Intent().setData(a)))
    }

    @Test
    fun aClosedPickerGivesNothing() {
        assertEquals(0, chosenFiles(Activity.RESULT_CANCELED, Intent().setData(a)).size)
        assertEquals(0, chosenFiles(Activity.RESULT_OK, null).size)
    }

    /** A page whose file input fills the screen: a tap on it opens the
     *  picker (the test's files here), and the page sees what was picked. */
    @Test
    fun aPageGetsThePickedFiles() {
        val context = compose.activity
        val file = File(context.cacheDir, "Attachment.txt").apply { writeText("hello") }
        TestSeams.pickFiles = { listOf(Uri.fromFile(file)) }
        // Web views are made on the main thread.
        lateinit var views: WebViews
        lateinit var place: com.danvics.hearth.links.WebPlace
        compose.runOnUiThread {
            views = WebViews(context, "https://example.com")
            place = views.place("chooser")
        }
        val html = """<!doctype html><meta name=viewport content="width=device-width">
            <input id=f type=file multiple style="position:fixed;inset:0;width:100%;height:100%;opacity:0.01"
              onchange="document.title = this.files.length + ':' + this.files[0].name">"""
        compose.setContent {
            HearthTheme("#0f6cbd") {
                WebPage("Chooser", views, place, onBack = null, ask = LeaveAsk(false) {}, tag = "chooser-page")
            }
        }
        compose.runOnUiThread {
            place.start { it.loadDataWithBaseURL("https://example.com/", html, "text/html", "utf-8", null) }
        }
        compose.waitUntil(15_000) { place.painted && !place.loading }
        compose.onNodeWithTag("chooser-page").performClick()
        var title = ""
        compose.waitUntil(15_000) {
            val got = CountDownLatch(1)
            compose.runOnUiThread { place.view.evaluateJavascript("document.title") { title = it.trim('"'); got.countDown() } }
            got.await(5, TimeUnit.SECONDS)
            title.isNotEmpty()
        }
        assertEquals("1:Attachment.txt", title)
        compose.runOnUiThread { views.forget() }
    }
}
