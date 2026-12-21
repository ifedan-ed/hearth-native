package com.danvics.hearth.links

import android.content.ComponentCallbacks2
import android.content.Context
import android.content.res.Configuration
import android.net.ConnectivityManager
import android.os.SystemClock
import com.danvics.hearth.core.HearthInterface
import kotlin.coroutines.resume
import kotlinx.coroutines.suspendCancellableCoroutine
import org.json.JSONArray
import org.json.JSONObject

/**
 * One web page kept loaded and hidden for opening office documents (and
 * PDFs and books, which open in the same Hearth web app). Without it each
 * open was a new page: a web ticket, Hearth's exchange, Hearth's code and
 * the person's data loaded again, then the engine, about 12 s on a phone.
 * With it an open is a move inside a page that has all of that already
 * (Hearth's app bridge, window.hearthApp in web/src/lib/inApp.ts), and the
 * page readies the editor ahead for the office documents Files shows
 * (prepare: the editor's code and fonts fetched, and on a tablet an editor
 * kept ready, as the web Files listing gives them).
 *
 * It is made only on an unmetered network, after the app has settled
 * (warm). When idle it can be dropped on a memory warning and made
 * again on the next warm. A Hearth without the bridge (older than
 * the apps' build) leaves opens as they were: open answers false.
 */
class KeptOffice(private val context: Context, private val core: HearthInterface, private val views: WebViews) {
    /** Names last prepared and when: the same documents are not asked for
     *  again within [PREPARE_EVERY_MS]. */
    private var prepared = emptySet<String>()
    private var preparedAt = 0L

    /** The kept page, when it is loaded. */
    private fun page(): WebPlace? = if (views.has(KEY)) views.place(KEY).takeIf { it.painted && !it.loading } else null

    /** Whether the device's network costs nothing per byte (Wi-Fi, a wired one). */
    private fun unmetered(): Boolean {
        val cm = context.getSystemService(ConnectivityManager::class.java) ?: return false
        return cm.activeNetwork != null && !cm.isActiveNetworkMetered
    }

    /** Loads the kept page, on an unmetered network, if it is not there. */
    suspend fun warm() {
        if (views.has(KEY) || !unmetered()) return
        openPlace(core, views, KEY, IDLE)
    }

    /** Asks the kept page to ready the editor for [names] (office
     *  documents a list shows), throttled; nothing on a metered network. */
    fun prepare(names: List<String>) {
        val p = page() ?: return
        val now = SystemClock.elapsedRealtime()
        if (prepared.containsAll(names) && now - preparedAt < PREPARE_EVERY_MS) return
        if (!unmetered()) return
        prepared = prepared + names
        preparedAt = now
        // Lists read their rows while drawing: the ask goes after the frame.
        val js = "window.hearthApp && window.hearthApp.prepare(${JSONArray(names)})"
        p.view.post { p.view.evaluateJavascript(js, null) }
    }

    /** Opens [path] in the kept page: true when it did (the caller then
     *  shows [KEY]), false when there is no kept page or no bridge. */
    suspend fun open(path: String): Boolean {
        val p = page() ?: return false
        // The waiting page's title is not this file's: the bar shows the
        // file's name until the opened page names itself.
        p.forgetTitle()
        val js = "(function(){if(!window.hearthApp)return false;window.hearthApp.open(${JSONObject.quote(path)});return true})()"
        return memory.open {
            suspendCancellableCoroutine { c -> p.view.evaluateJavascript(js) { c.resume(it == "true") } }
        }
    }

    /** Back from an open: the kept page returns to where it waits (the
     *  open's screen goes, and with it its editor). */
    fun close() {
        page()?.view?.evaluateJavascript("history.back()", null)
        memory.close()
    }

    /** Drops the kept page (memory asked for back; signed out). */
    fun drop() {
        views.drop(KEY)
        prepared = emptySet()
    }

    /** Sign-out clears all WebViews independently of memory warnings. */
    internal val memory = KeptOfficeMemory(::drop)

    companion object {
        /** The kept page's place in [WebViews]. */
        const val KEY = "office-kept"

        /** Where the kept page waits: Recent, a small Hearth page that
         *  lists recent documents (which readies the editor for them too). */
        const val IDLE = "/files/recent"

        private const val PREPARE_EVERY_MS = 60_000L

        /** The trim levels at which the idle page is dropped. */
        @Suppress("DEPRECATION")
        fun dropsAt(level: Int): Boolean =
            level == ComponentCallbacks2.TRIM_MEMORY_RUNNING_LOW ||
                level == ComponentCallbacks2.TRIM_MEMORY_RUNNING_CRITICAL ||
                level >= ComponentCallbacks2.TRIM_MEMORY_BACKGROUND
    }
}

/** On the main thread, from the bridge request until Back, the page is
 *  in use even when the app is in the background or the view is detached. */
internal class KeptOfficeMemory(private val drop: () -> Unit) : ComponentCallbacks2 {
    private var opening = 0
    private var shown = false

    suspend fun open(attempt: suspend () -> Boolean): Boolean {
        opening++
        try {
            return attempt().also { if (it) shown = true }
        } finally {
            opening--
        }
    }

    fun close() { shown = false }

    private fun trim() {
        if (opening == 0 && !shown) drop()
    }

    override fun onTrimMemory(level: Int) {
        if (KeptOffice.dropsAt(level)) trim()
    }

    override fun onConfigurationChanged(newConfig: Configuration) {}

    @Deprecated("Android's own; onTrimMemory has the levels")
    override fun onLowMemory() = trim()
}
