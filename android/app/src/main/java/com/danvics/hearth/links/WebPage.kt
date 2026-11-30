package com.danvics.hearth.links

import android.view.ViewGroup
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.SemanticsPropertyKey
import androidx.compose.ui.semantics.SemanticsPropertyReceiver
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.swiperefreshlayout.widget.SwipeRefreshLayout
import com.danvics.hearth.ui.HearthTopBar

/**
 * One of Hearth's web pages in the app's own frame (docs/design.md, "Web
 * screens"): the native bar with [title] (and back when [onBack] is
 * given), the page under it on the theme's ground, pull to refresh, and
 * back walking the page's history before leaving. The page itself is
 * Hearth's web app in app mode (no header of its own), so the screen
 * reads as the app's, not as a browser.
 *
 * [place]'s view is kept by [WebViews] across visits, its first page
 * started by whoever opened the place (openPlace, a share's screen).
 */
@Composable
fun WebPage(
    title: String,
    views: WebViews,
    place: WebPlace,
    onBack: (() -> Unit)?,
    tag: String,
    /** Back goes through the page's own history first (false: back is
     *  the screen's at once, as for the kept Office page, whose history
     *  holds where it waits). */
    pageHistory: Boolean = true,
    actions: @Composable RowScope.() -> Unit = {},
) {
    views.attach(place)
    // The page's file inputs open the system's picker; a picker closed
    // without a choice answers with nothing, as the page expects.
    val pending = remember { arrayOfNulls<android.webkit.ValueCallback<Array<android.net.Uri>>>(1) }
    val picker = androidx.activity.compose.rememberLauncherForActivityResult(
        androidx.activity.result.contract.ActivityResultContracts.StartActivityForResult(),
    ) { r ->
        pending[0]?.onReceiveValue(chosenFiles(r.resultCode, r.data))
        pending[0] = null
    }
    androidx.compose.runtime.DisposableEffect(place) {
        place.chooser = { callback, params ->
            pending[0]?.onReceiveValue(null)
            pending[0] = null
            // A UI test's files in place of the system's picker.
            val seam = com.danvics.hearth.files.TestSeams.pickFiles
            if (seam != null) {
                callback.onReceiveValue(seam().toTypedArray())
            } else {
                pending[0] = callback
                val intent = params.createIntent().putExtra(android.content.Intent.EXTRA_ALLOW_MULTIPLE, params.mode == android.webkit.WebChromeClient.FileChooserParams.MODE_OPEN_MULTIPLE)
                try {
                    picker.launch(intent)
                } catch (e: android.content.ActivityNotFoundException) {
                    callback.onReceiveValue(null)
                    pending[0] = null
                }
            }
        }
        onDispose { place.chooser = null }
    }
    // The page's own history first; then the screen's back, if it has one.
    BackHandler(enabled = (pageHistory && place.canGoBack) || onBack != null) {
        if (pageHistory && place.view.canGoBack()) place.view.goBack() else onBack?.invoke()
    }
    val ground = MaterialTheme.colorScheme.background
    val accent = MaterialTheme.colorScheme.primary
    Column(Modifier.fillMaxSize().background(ground)) {
        HearthTopBar(title, onBack = onBack, actions = actions)
        Box(Modifier.fillMaxWidth().height(2.dp)) {
            if (place.loading) LinearProgressIndicator(Modifier.fillMaxWidth().height(2.dp), color = accent, trackColor = ground)
        }
        // One node per place: switching tabs from one web place to another
        // must not reuse the frame holding the other place's view.
        key(place) { AndroidView(
            modifier = Modifier.fillMaxSize().testTag(tag).semantics { webPath = place.path },
            factory = { context ->
                PinchAwareRefresh(context).apply {
                    // A view kept from an earlier visit leaves its old frame first.
                    (place.view.parent as? ViewGroup)?.removeView(place.view)
                    addView(place.view)
                    setOnChildScrollUpCallback { _, _ -> !place.scroll.atTop || pinching }
                    setOnRefreshListener {
                        place.view.reload()
                        isRefreshing = false
                    }
                }
            },
            update = { layout ->
                // The theme's ground behind the page: no white before the
                // first paint, none between pages.
                place.view.setBackgroundColor(ground.toArgb())
                place.view.alpha = if (place.painted) 1f else 0f
                layout.setColorSchemeColors(accent.toArgb())
                layout.setProgressBackgroundColorSchemeColor(ground.toArgb())
            },
        ) }
    }
}

/** The path of the page a web screen shows, in its semantics: not read
 *  aloud (no accessibility role reads a custom key); for the UI tests. */
val WebPath = SemanticsPropertyKey<String>("WebPath")
var SemanticsPropertyReceiver.webPath by WebPath

/**
 * Pull to refresh that never starts during a gesture of two or more
 * fingers (a pinch to zoom a PDF at the top of its page): from the second
 * finger down until all are up, the gesture belongs to the page.
 */
class PinchAwareRefresh(context: android.content.Context) : SwipeRefreshLayout(context) {
    /** Two or more fingers are, or were in this gesture, on the screen. */
    var pinching = false
        private set

    override fun onInterceptTouchEvent(ev: android.view.MotionEvent): Boolean {
        when (ev.actionMasked) {
            android.view.MotionEvent.ACTION_DOWN -> pinching = false
            android.view.MotionEvent.ACTION_POINTER_DOWN -> pinching = true
        }
        if (pinching || ev.pointerCount > 1) {
            pinching = true
            return false
        }
        return super.onInterceptTouchEvent(ev)
    }

    // A second finger arriving after a pull began: the pull is cancelled
    // and the rest of the gesture goes to the page.
    override fun onTouchEvent(ev: android.view.MotionEvent): Boolean {
        if (ev.actionMasked == android.view.MotionEvent.ACTION_POINTER_DOWN && !pinching) {
            pinching = true
            val cancel = android.view.MotionEvent.obtain(ev).apply { action = android.view.MotionEvent.ACTION_CANCEL }
            super.onTouchEvent(cancel)
            cancel.recycle()
            return false
        }
        if (pinching) return false
        return super.onTouchEvent(ev)
    }
}
