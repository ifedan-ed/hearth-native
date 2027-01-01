package com.danvics.hearth.links

import android.annotation.SuppressLint
import android.app.DownloadManager
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.net.Uri
import android.os.Environment
import android.util.Log
import android.webkit.ConsoleMessage
import android.webkit.CookieManager
import android.webkit.URLUtil
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.view.ViewGroup
import android.webkit.JavascriptInterface
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.danvics.hearth.BuildConfig

/**
 * The web screens' web views, one per place, kept for the life of the
 * signed-in shell (docs/design.md, "Web screens"): a place opened again
 * shows its page as it was left, at once, with no second load; switching
 * tabs never shows a blank view. [forget] drops them all (sign-out, or
 * the system asking for memory back).
 *
 * Every view tells Hearth's page it is inside the app (the user agent's
 * "HearthApp/<version>"), so the page leaves out its own header and the
 * app's bar stands in its place (Hearth's web/src/lib/inApp.ts).
 */
class WebViews(private val context: Context, origin: String) {
    /** Hearth's origin ([origin]: its address, or any address on it):
     *  the pages the views keep. */
    private val hearth = WebOrigin(origin)

    private val views = HashMap<String, WebPlace>()

    /** The place [key]'s view, made on first use. */
    fun place(key: String): WebPlace = views.getOrPut(key) { WebPlace(make()) }

    /** Whether [key] has a view already (loaded or loading). */
    fun has(key: String): Boolean = key in views

    /** Drops [key]'s view (a page opened once, such as a share's). */
    fun drop(key: String) {
        views.remove(key)?.let { place ->
            // A sign-in still under way in this view will not finish.
            place.finished?.invoke(false)
            place.finished = null
            place.view.destroy()
        }
    }

    /** Drops every view. */
    fun forget() {
        views.values.forEach { it.view.destroy() }
        views.clear()
        session = null
        base = ""
    }

    /**
     * The web session's sign-in: the first place's ticket exchange, done
     * when its page has loaded (true) or failed (false). The views share
     * one cookie jar, so that one exchange signs every view in; a second
     * exchange would end the first one's session on Hearth and leave the
     * pages already loaded with a stale CSRF token (Talk's first open
     * then failed: "Something went wrong"). Later places wait for it and
     * load their page directly (openPlace).
     */
    internal var session: kotlinx.coroutines.CompletableDeferred<Boolean>? = null

    /** Hearth's origin, from the first exchange's address. */
    internal var base = ""

    @SuppressLint("SetJavaScriptEnabled", "JavascriptInterface") // Hearth's pages are a web app, of the app's own Hearth.
    private fun make(): WebView = WebView(context).apply {
        settings.javaScriptEnabled = true
        settings.domStorageEnabled = true
        settings.userAgentString = settings.userAgentString + " HearthApp/" + BuildConfig.VERSION_NAME
        // No scrollbars of the view's own: the page draws its own, as in a browser tab.
        isVerticalScrollBarEnabled = false
        layoutParams = ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
    }

    /** Wires [place]'s view to its screen's state; links off this Hearth
     *  open in the browser. */
    internal fun attach(place: WebPlace) {
        if (place.wired) return
        place.wired = true
        val view = place.view
        view.addJavascriptInterface(place.scroll, "HearthApp")
        view.webChromeClient = object : WebChromeClient() {
            // The page's errors in the device's log (hearth.web), where a
            // web screen that fails on a phone can be read, without the
            // addresses they came with (WebConsole).
            override fun onConsoleMessage(m: ConsoleMessage): Boolean {
                if (m.messageLevel() == ConsoleMessage.MessageLevel.ERROR || m.messageLevel() == ConsoleMessage.MessageLevel.WARNING) {
                    Log.w("hearth.web", WebConsole.line(m.message(), m.sourceId(), m.lineNumber()))
                }
                return true
            }

            // The page's own title: the bar over a page that moves by
            // itself follows it (WebScreen's followsPage).
            override fun onReceivedTitle(view: WebView, title: String?) {
                place.pageTitle = title
            }

            // An <input type=file> (a mail's attachment, an upload on a
            // web screen): the system's picker, through the screen showing
            // the place (WebPage); none shown, the page gets nothing.
            override fun onShowFileChooser(view: WebView, callback: ValueCallback<Array<Uri>>, params: FileChooserParams): Boolean {
                val chooser = place.chooser ?: return false
                chooser(callback, params)
                return true
            }
        }
        // Download on one of Hearth's pages: into the phone's Downloads by
        // the system's own downloader, asked for as the page was.
        view.setDownloadListener { url, agent, disposition, mime, _ ->
            val from = Uri.parse(url)
            if (hearth.step(from.scheme, from.host, from.port) == WebStep.STAY) {
                val name = URLUtil.guessFileName(url, disposition, mime)
                val request = DownloadManager.Request(from).setTitle(name).setMimeType(mime).addRequestHeader("User-Agent", agent)
                    .setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED)
                    .setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, name)
                CookieManager.getInstance().getCookie(url)?.let { request.addRequestHeader("Cookie", it) }
                view.context.getSystemService(DownloadManager::class.java).enqueue(request)
            }
        }
        view.webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                val to = request.url
                when (hearth.step(to.scheme, to.host, to.port)) {
                    WebStep.STAY -> return false
                    WebStep.SYSTEM -> try {
                        view.context.startActivity(Intent(Intent.ACTION_VIEW, to))
                    } catch (e: ActivityNotFoundException) {
                        // Nothing on the device opens it; the page stays.
                    }
                    WebStep.NOWHERE -> Unit
                }
                return true
            }

            override fun onPageStarted(view: WebView, url: String?, favicon: Bitmap?) {
                place.loading = true
                view.evaluateJavascript(ERROR_WATCH, null)
            }

            // The first paint of the new page: the view shows from here on,
            // so the theme's ground, never a white page, is what shows before.
            // The sign-in's page did not load (no network, Hearth down):
            // the places waiting for it make their own.
            override fun onReceivedError(view: WebView, request: WebResourceRequest, error: android.webkit.WebResourceError) {
                if (request.isForMainFrame) {
                    if (!place.painted) {
                        place.unreachable = when (error.errorCode) {
                            WebViewClient.ERROR_HOST_LOOKUP, WebViewClient.ERROR_CONNECT,
                            WebViewClient.ERROR_IO, WebViewClient.ERROR_TIMEOUT -> true
                            else -> false
                        }
                    }
                    place.finished?.invoke(false)
                    place.finished = null
                }
            }

            override fun onPageCommitVisible(view: WebView, url: String?) {
                // Every new page learns the bar's height before it is seen.
                place.applyInset()
                place.canGoBack = view.canGoBack()
                place.painted = true
                com.danvics.hearth.app.Timings.end(place.paintSpan)
            }

            override fun onPageFinished(view: WebView, url: String?) {
                place.loading = false
                place.painted = true
                place.finished?.invoke(true)
                place.finished = null
                place.path = url?.let(::address).orEmpty()
                place.canGoBack = view.canGoBack()
                place.applyInset()
                view.evaluateJavascript(TOUCH_WATCH, null)
            }

            override fun doUpdateVisitedHistory(view: WebView, url: String?, isReload: Boolean) {
                place.canGoBack = view.canGoBack()
                // The history may be updated just after this is told (a
                // page's own move, pushState): read again once it has.
                view.post { place.canGoBack = view.canGoBack() }
                // A move inside the page (Hearth's own navigation) too.
                url?.let { place.path = address(it) }
            }
        }
    }

    companion object {
        /**
         * The page's failures that a web view keeps to itself, into its
         * console (and so the device's log, hearth.web): a worker that does
         * not start or fails (the console of a worker is not the page's),
         * and a promise rejected with nobody to catch it; and Hearth's own
         * timing marks (performance.mark "hearth-…", such as Office's
         * hearth-office-loaded), with their time from the page's start, so
         * a release build's screens can be timed from the log. Installed as
         * each page starts, before the page's own scripts run.
         */
        private const val ERROR_WATCH = """
(function () {
  if (window.__hearthErrorWatch) return;
  window.__hearthErrorWatch = true;
  var W = window.Worker;
  if (W) {
    var Watched = function (url, options) {
      var w = new W(url, options);
      var name = (options && options.name) || String(url);
      w.addEventListener('error', function (e) { console.error('worker ' + name + ': ' + (e.message || 'failed') + ' ' + (e.filename || '') + ':' + (e.lineno || 0)); });
      w.addEventListener('messageerror', function () { console.error('worker ' + name + ': message could not be read'); });
      return w;
    };
    Watched.prototype = W.prototype;
    window.Worker = Watched;
  }
  if (window.PerformanceObserver) {
    try {
      new PerformanceObserver(function (list) {
        list.getEntries().forEach(function (m) {
          if (m.name.indexOf('hearth-') === 0) console.warn('mark ' + m.name + ' ' + Math.round(m.startTime));
        });
      }).observe({ type: 'mark', buffered: true });
    } catch (e) {}
  }
  window.addEventListener('unhandledrejection', function (e) {
    var r = e.reason;
    console.error('unhandled: ' + (r && (r.stack || r.message) || String(r)));
  });
})();
"""

        /**
         * Tells the app, at each touch, whether what is under the finger
         * is scrolled down: the page scrolls inside its own panes, so the
         * view's own scroll position is always 0, and pull to refresh
         * must not start while a pane is scrolled. Installed once a page.
         */
        private const val TOUCH_WATCH = """
(function () {
  if (window.__hearthTouchWatch) return;
  window.__hearthTouchWatch = true;
  document.addEventListener('touchstart', function (e) {
    // Two fingers (a pinch, a zoom) are never a pull to refresh.
    if (e.touches.length > 1) { HearthApp.atTop(false); return; }
    var top = true;
    for (var n = e.target; n && n.nodeType === 1; n = n.parentElement) {
      if (n.scrollTop > 0) { top = false; break; }
    }
    var s = document.scrollingElement;
    if (s && s.scrollTop > 0) top = false;
    HearthApp.atTop(top);
  }, { passive: true, capture: true });
})();
"""
    }
}

/** One web place: its view and what its screen draws from. */
class WebPlace internal constructor(val view: WebView) {
    internal var wired = false

    /** Whether its first page was asked for (the ticket's exchange). */
    var started by mutableStateOf(false)
        private set

    /** A page is loading (the bar's thin progress line). */
    var loading by mutableStateOf(false)
        internal set

    /** Some page has painted: until then the view stays hidden on the
     *  theme's ground. */
    var painted by mutableStateOf(false)
        internal set

    /** The first page could not reach Hearth, including when another
     *  view has already signed in and opening it needs no ticket. */
    var unreachable by mutableStateOf(false)
        internal set

    /** The address of the page shown, its path and query ("/typst/7?edit=1";
     *  the screen's semantics carry it, so a test can tell which page a
     *  place shows and how it was asked for). */
    var path by mutableStateOf("")
        internal set

    /** The page has somewhere to go back to. */
    var canGoBack by mutableStateOf(false)
        internal set

    /** The page's own title (WebChromeClient.onReceivedTitle). */
    var pageTitle by mutableStateOf<String?>(null)
        internal set

    /** The page's title is no longer the one to show (the kept page,
     *  about to move to another file); the next title it sets is. */
    fun forgetTitle() {
        pageTitle = null
    }

    /** The speed span of this place's first paint (Timings.webPaint). */
    internal var paintSpan = ""

    /** Opens the system's picker for the page's file input (set by the
     *  screen showing the place); answers through the callback. */
    internal var chooser: ((ValueCallback<Array<Uri>>, WebChromeClient.FileChooserParams) -> Unit)? = null

    /** Told once when the first page finishes loading (the session's
     *  sign-in, WebViews.session). */
    internal var finished: ((Boolean) -> Unit)? = null

    /** Pull to refresh's question: is the touched pane at its top? */
    internal val scroll = ScrollWatch()

    /** How much of the view's foot the app covers, in CSS pixels (dp):
     *  the gesture or button bar, where the view reaches the screen's
     *  foot. Hearth's page keeps its last content and its foot bars above
     *  it (--app-bottom-inset, web/src/lib/inApp.ts). */
    private var bottomInset = -1

    /** Sets the covered foot (WebPage measures it), and tells the page
     *  when it changes. */
    fun setBottomInset(dp: Int) {
        if (dp == bottomInset) return
        bottomInset = dp
        applyInset()
    }

    /** Tells the page shown the covered foot (again after each new page). */
    internal fun applyInset() {
        if (bottomInset < 0) return
        view.evaluateJavascript("document.documentElement.style.setProperty('--app-bottom-inset','${bottomInset}px')", null)
    }

    /** Loads [start] once. */
    fun start(start: (WebView) -> Unit) {
        if (started) return
        started = true
        start(view)
    }
}

/** What the page's touch watch reports (from the web view's thread). */
internal class ScrollWatch {
    @Volatile
    var atTop = true
        private set

    @JavascriptInterface
    fun atTop(top: Boolean) {
        atTop = top
    }
}

/** A page's address within Hearth: the URL's path and its query, if any. */
internal fun address(url: String): String {
    val u = Uri.parse(url)
    return u.path.orEmpty() + (u.encodedQuery?.let { "?$it" } ?: "")
}
