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
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.navigationBars
import kotlin.math.roundToInt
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
@OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
@Composable
fun WebPage(
    title: String,
    views: WebViews,
    place: WebPlace,
    onBack: (() -> Unit)?,
    /** A link waiting closes the screen, once the page has saved. */
    ask: LeaveAsk,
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
    val ground = MaterialTheme.colorScheme.background
    val accent = MaterialTheme.colorScheme.primary
    // Back in the bar whenever the page has somewhere to go back to (a
    // book opened from Library, a mail from its list), as the system's
    // back gesture does; else the screen's own back, if any.
    val back = officeBack(place, if (pageHistory && place.canGoBack) ({ place.view.goBack() }) else onBack, onBack, ask)
    BackHandler(enabled = back != null) { back?.invoke() }
    // The covered foot: how far the view reaches into the system's bars
    // at the screen's foot (none with the phones' foot below it; the
    // gesture bar on a screen opened over it, and on tablets). With the
    // keyboard up the page's own keyboard handling takes over.
    val density = LocalDensity.current
    val navBottom = WindowInsets.navigationBars.getBottom(density)
    val imeUp = WindowInsets.isImeVisible
    val root = LocalView.current.rootView
    Column(Modifier.fillMaxSize().background(ground)) {
        // The main places' leading button (the Copilot's), once the page
        // has started as before it (WebScreen); none elsewhere.
        HearthTopBar(title, onBack = back, lead = com.danvics.hearth.ui.LocalLeadButton.current, actions = actions)
        Box(Modifier.fillMaxWidth().height(2.dp)) {
            if (place.loading) LinearProgressIndicator(Modifier.fillMaxWidth().height(2.dp), color = accent, trackColor = ground)
        }
        // One node per place: switching tabs from one web place to another
        // must not reuse the frame holding the other place's view.
        key(place) { AndroidView(
            modifier = Modifier.fillMaxSize().testTag(tag).semantics { webPath = place.path }.onGloballyPositioned { c ->
                val bottom = c.boundsInRoot().bottom
                val covered = if (imeUp) 0f else (bottom - (root.height - navBottom)).coerceAtLeast(0f)
                place.setBottomInset(with(density) { covered.toDp().value.roundToInt() })
            },
            factory = { context ->
                PinchAwareRefresh(context).apply {
                    // A view kept from an earlier visit leaves its old frame first.
                    (place.view.parent as? ViewGroup)?.removeView(place.view)
                    addView(place.view)
                    // No pull to refresh over an office document: the
                    // editor scrolls its own canvas inside a frame the
                    // page cannot see into, so the page always looks "at
                    // its top" and a drag down in the document was also
                    // taken as a pull, which shook it (Maintainer, 2026-12-06).
                    setOnChildScrollUpCallback { _, _ -> !place.scroll.atTop || pinching || mayHostOffice(place.path) }
                    setOnRefreshListener {
                        // A gesture begun before the page changed can finish late.
                        if (!mayHostOffice(place.path)) place.view.reload()
                        isRefreshing = false
                    }
                }
            },
            update = { layout ->
                // The theme's ground behind the page: no white before the
                // first paint, none between pages.
                place.view.setBackgroundColor(ground.toArgb())
                // An office document fills the view and scrolls itself:
                // no refresh spinner and no overscroll glow from the view.
                val office = isOfficePath(place.path)
                layout.isEnabled = !mayHostOffice(place.path)
                place.view.overScrollMode = if (office) android.view.View.OVER_SCROLL_NEVER else android.view.View.OVER_SCROLL_IF_CONTENT_SCROLLS
                place.view.alpha = if (place.painted) 1f else 0f
                layout.setColorSchemeColors(accent.toArgb())
                layout.setProgressBackgroundColorSchemeColor(ground.toArgb())
            },
        ) }
    }
}

/** The address of the page a web screen shows (path and query,
 *  WebPlace.path), in its semantics: not read aloud (no accessibility
 *  role reads a custom key); for the UI tests. */
val WebPath = SemanticsPropertyKey<String>("WebPath")
var SemanticsPropertyReceiver.webPath by WebPath

/** Whether [path] is an office document's page (Hearth's /office/<id>). */
internal fun isOfficePath(path: String): Boolean = path.startsWith("/office/")

/** A public link can open its editor in front of the same page. Keep
 *  ordinary scrolling there, but do not let a pull reload the draft. */
internal fun mayHostOffice(path: String): Boolean = isOfficePath(path) || path.startsWith("/s/")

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
