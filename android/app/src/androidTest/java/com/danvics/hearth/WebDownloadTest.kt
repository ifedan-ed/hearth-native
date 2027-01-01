package com.danvics.hearth

import android.app.DownloadManager
import android.webkit.CookieManager
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.app.MainActivity
import com.danvics.hearth.links.WebViews
import java.net.InetAddress
import java.net.ServerSocket
import java.util.concurrent.CopyOnWriteArrayList
import kotlin.concurrent.thread
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/** Download on one of Hearth's pages in the app (a shared link's): the
 *  file goes into the phone's Downloads. The tap did nothing. */
@RunWith(AndroidJUnit4::class)
class WebDownloadTest {
    @Test
    fun aPagesDownloadReachesThePhone() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val ctx = instrumentation.targetContext
        val downloads = ctx.getSystemService(DownloadManager::class.java)
        val name = "Trip plan ${System.nanoTime()}.txt"
        val asked = CopyOnWriteArrayList<String>()
        val server = ServerSocket(0, 20, InetAddress.getByName("127.0.0.1"))
        val origin = "http://127.0.0.1:${server.localPort}"
        thread(isDaemon = true) {
            while (!server.isClosed) {
                val s = runCatching { server.accept() }.getOrNull() ?: break
                thread(isDaemon = true) {
                    runCatching {
                        s.use {
                            val head = s.getInputStream().bufferedReader().let { r -> generateSequence { r.readLine()?.takeIf(String::isNotEmpty) }.toList() }
                            val file = head.first().contains("/file")
                            if (file) asked += head.joinToString("\n")
                            val body = if (file) "the plan" else "<a id=d href=/file download>Download</a>"
                            val more = if (file) "Content-Disposition: attachment; filename=\"$name\"\r\nContent-Type: text/plain" else "Set-Cookie: share=opened\r\nContent-Type: text/html"
                            s.getOutputStream().write("HTTP/1.1 200 OK\r\n$more\r\nContent-Length: ${body.length}\r\nConnection: close\r\n\r\n$body".toByteArray())
                        }
                    }
                }
            }
        }
        var id = -1L
        try {
            Device.launch().use { scenario: ActivityScenario<MainActivity> ->
                scenario.onActivity { activity ->
                    val views = WebViews(activity, origin)
                    val place = views.place("share")
                    views.attach(place)
                    place.finished = { place.view.evaluateJavascript("document.getElementById('d').click()", null) }
                    place.view.loadUrl("$origin/")
                }
                val end = System.currentTimeMillis() + 30_000
                while (id < 0 && System.currentTimeMillis() < end) {
                    downloads.query(DownloadManager.Query().setFilterByStatus(DownloadManager.STATUS_SUCCESSFUL)).use { c ->
                        while (c.moveToNext()) {
                            if (c.getString(c.getColumnIndexOrThrow(DownloadManager.COLUMN_TITLE)) == name) id = c.getLong(c.getColumnIndexOrThrow(DownloadManager.COLUMN_ID))
                        }
                    }
                    Thread.sleep(250)
                }
                assertTrue("the page's link was followed", asked.isNotEmpty())
                assertTrue("$name is in Downloads", id >= 0)
                assertEquals("the plan", downloads.openDownloadedFile(id).use { java.io.FileInputStream(it.fileDescriptor).bufferedReader().readText() })
                assertTrue("asked for as the page was", asked.last().contains("share=opened"))
            }
        } finally {
            if (id >= 0) downloads.remove(id)
            server.close()
            CookieManager.getInstance().removeAllCookies(null)
        }
    }
}
