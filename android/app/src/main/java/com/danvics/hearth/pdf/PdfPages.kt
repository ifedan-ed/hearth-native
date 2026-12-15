package com.danvics.hearth.pdf

import android.graphics.Bitmap
import android.os.SystemClock
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.danvics.hearth.app.Timings
import com.danvics.hearth.core.PdfPageSize
import com.danvics.hearth.core.PdfRect
import java.io.File
import kotlin.math.roundToInt

/**
 * A range of text to draw over the pages (the Library's read-aloud
 * follows the voice with it): boxes in a page's view space (points,
 * top-left origin), as the core's text layer gives them.
 */
data class PdfHighlight(val page: Int, val rects: List<PdfRect>)

/**
 * The reader's state, the narrow interface the PDF screen and the
 * Library both use: which page is in view, going to a place, the zoom, and
 * a highlighted range.
 */
@Stable
class PdfReaderState(firstPage: Int = 0) {
    val list = LazyListState(firstVisibleItemIndex = firstPage)

    /** The page most in view, from 0. */
    val visiblePage: Int by derivedStateOf {
        val info = list.layoutInfo
        val mid = (info.viewportStartOffset + info.viewportEndOffset) / 2
        info.visibleItemsInfo.firstOrNull { it.offset <= mid && it.offset + it.size >= mid }?.index ?: list.firstVisibleItemIndex
    }

    /** How many times the page width the pages are shown (1 to [MAX_ZOOM]). */
    var zoom by mutableFloatStateOf(1f)

    /** A range drawn over the text, or none. */
    var highlight by mutableStateOf<PdfHighlight?>(null)

    /** The pages' scale (pixels per point) at [page], set as they are laid
     *  out: what [goTo] needs to reach a place down a page. */
    internal var scaleOf: (Int) -> Float = { 1f }

    /** Shows [page] (from 0), [top] points down it when given. */
    suspend fun goTo(page: Int, top: Double? = null) {
        val offset = top?.let { (it * scaleOf(page)).roundToInt() } ?: 0
        list.scrollToItem(page.coerceAtLeast(0), offset)
    }

    companion object {
        const val MAX_ZOOM = 4f
    }
}

/** Space between pages and around them. */
private val PageGap = 8.dp

/** Picture widths go up in steps, so a pinch draws a few sizes, not each. */
private const val WIDTH_STEP = 256

/**
 * The pages of a PDF one under another, drawn by [bitmaps] from [file]
 * ([version] bumps after a change), laid out at the core's [sizes] before
 * any is drawn. Pinch to zoom (two fingers; one finger scrolls, or goes
 * to the page's [pageInput] when a tool takes it). Each page carries
 * [overlay], drawn in its own space: `scale` is pixels per point.
 */
@Composable
fun PdfPages(
    file: File?,
    version: Int,
    sizes: List<PdfPageSize>,
    bitmaps: PageBitmaps,
    state: PdfReaderState,
    modifier: Modifier = Modifier,
    pageInput: Modifier.(page: Int, scale: Float) -> Modifier = { _, _ -> this },
    overlay: @Composable BoxScope.(page: Int, scale: Float) -> Unit = { _, _ -> },
) {
    val density = LocalDensity.current
    BoxWithConstraints(
        modifier
            .fillMaxSize()
            .background(Color(0xFF8A8A8E).copy(alpha = 0.18f))
            .pointerInput(state) { pinch(state) },
    ) {
        val gap = with(density) { PageGap.toPx() }
        val shownWidth = (constraints.maxWidth - 2 * gap) * state.zoom
        val drawWidth = ((shownWidth / WIDTH_STEP).roundToInt().coerceAtLeast(1)) * WIDTH_STEP
        state.scaleOf = { p -> sizes.getOrNull(p)?.let { (shownWidth / it.width).toFloat() } ?: 1f }
        val outer = if (state.zoom > 1f) Modifier.horizontalScroll(rememberScrollState()) else Modifier
        // Read here: inside the Box below its scope hides this one's.
        val fullHeight = maxHeight
        Box(outer) {
            LazyColumn(
                state = state.list,
                contentPadding = PaddingValues(PageGap),
                verticalArrangement = Arrangement.spacedBy(PageGap),
                modifier = Modifier.testTag("pdf-pages").let {
                    if (state.zoom > 1f) it.size(with(density) { (shownWidth + 2 * gap).toDp() }, fullHeight) else it.fillMaxSize()
                },
            ) {
                itemsIndexed(sizes) { page, size ->
                    val scale = (shownWidth / size.width).toFloat()
                    val w = with(density) { shownWidth.toDp() }
                    val h = with(density) { (size.height * scale).toFloat().toDp() }
                    Box(
                        Modifier
                            .size(w, h)
                            .background(Color.White)
                            .semantics { contentDescription = "Page ${page + 1}" }
                            .testTag("pdf-page-$page")
                            .pageInput(page, scale),
                    ) {
                        PagePicture(file, version, page, drawWidth, bitmaps, state)
                        overlay(page, scale)
                        state.highlight?.takeIf { it.page == page }?.let { hl -> Highlight(hl.rects, scale) }
                    }
                }
            }
        }
        // The pages around the one in view are drawn ahead, so turning to
        // them shows a picture already made (the 16 ms page turn): the
        // next ones in the way the reader is going first, far enough that
        // a fling passing two or three pages at once still lands on drawn
        // ones (the test machine's flings outran a lookahead of two), then the one
        // behind. As many ahead as the cache holds besides the page in
        // view and the one behind (pagesAhead): large tablet pages get
        // fewer, so drawing ahead never pushes out the page being read.
        val near = state.visiblePage
        var last by remember { mutableIntStateOf(near) }
        val step = if (near < last) -1 else 1
        SideEffect { last = near }
        LaunchedEffect(file, version, near, drawWidth) {
            val f = file ?: return@LaunchedEffect
            val size = sizes.getOrNull(near) ?: return@LaunchedEffect
            val pageBytes = drawWidth.toLong() * (drawWidth * size.height / size.width).toLong() * 4
            bitmaps.fit(pageBytes)
            val count = pagesAhead(pageBytes, bitmaps.capacity, LOOKAHEAD)
            // The pages on screen first, so drawing ahead never makes the
            // one being opened or turned to wait on the one drawing thread
            // (the tablet's first page went 172 -> 236 ms when it did).
            val shown = state.list.layoutInfo.visibleItemsInfo.map { it.index }
            val ahead = (1..count).map { near + it * step } + (near - step)
            for (p in shown) if (p in sizes.indices) bitmaps.page(f, version, p, drawWidth)
            for (p in ahead) if (p in sizes.indices && p !in shown) bitmaps.page(f, version, p, drawWidth, ahead = true)
        }
    }
}

/** One page's picture: the cached one at once, else drawn now. */
@Composable
private fun BoxScope.PagePicture(file: File?, version: Int, page: Int, width: Int, bitmaps: PageBitmaps, state: PdfReaderState) {
    var picture by remember(page) { mutableStateOf<Bitmap?>(null) }
    val shown = remember(page) { Shown() }
    LaunchedEffect(file, version, page, width) {
        val f = file ?: return@LaunchedEffect
        // Keep the old picture until the new one is there: no white flash
        // after an edit.
        (bitmaps.cached(version, page, width) ?: bitmaps.page(f, version, page, width))?.let { picture = it }
    }
    // Timed from the frame the page comes into view (placed on screen) to
    // the frame that draws its picture (this box's draw): a picture drawn
    // ahead shows in the very frame the page arrives, one not drawn yet
    // leaves the page white until it is. Only the first time each page
    // comes into view counts, not a redraw after an edit. A page brought
    // in by scrolling is a turn; those on screen when the file opens (or
    // after a jump) are logged apart as `pdf-page-open`, the first of
    // them also ending the first-page time.
    Box(
        Modifier
            .matchParentSize()
            .onPlaced {
                if (shown.placedAt == 0L) {
                    shown.placedAt = SystemClock.elapsedRealtimeNanos()
                    Snapshot.withoutReadObservation {
                        shown.turn = state.list.isScrollInProgress
                        shown.ready = picture != null
                    }
                }
            }
            .drawWithContent {
                drawContent()
                if (picture != null && !shown.logged && shown.placedAt != 0L) {
                    shown.logged = true
                    Timings.end(FIRST_PAGE)
                    PageTurns.record((SystemClock.elapsedRealtimeNanos() - shown.placedAt) / 1e6, shown.ready, shown.turn)
                }
            },
    ) {
        picture?.let { Image(it.asImageBitmap(), null, Modifier.matchParentSize(), contentScale = ContentScale.FillBounds) }
    }
}

/** One page's coming into view, for its timing (plain fields: set in
 *  layout and draw, never read by composition). */
private class Shown {
    var placedAt = 0L
    var turn = false
    var ready = false
    var logged = false
}

/** A highlighted range: the boxes filled in a soft yellow. */
@Composable
private fun BoxScope.Highlight(rects: List<PdfRect>, scale: Float) {
    Canvas(Modifier.matchParentSize()) {
        for (r in rects) {
            drawRect(
                Color(0x66FFD400),
                topLeft = Offset((r.x0 * scale).toFloat(), (r.y0 * scale).toFloat()),
                size = androidx.compose.ui.geometry.Size(((r.x1 - r.x0) * scale).toFloat(), ((r.y1 - r.y0) * scale).toFloat()),
            )
        }
    }
}

/** Two fingers pinch the zoom; one finger is left to scrolling and tools. */
private suspend fun androidx.compose.ui.input.pointer.PointerInputScope.pinch(state: PdfReaderState) {
    awaitEachGesture {
        awaitFirstDown(requireUnconsumed = false)
        var last = 0f
        do {
            val event = awaitPointerEvent()
            val down = event.changes.filter { it.pressed }
            if (down.size >= 2) {
                val d = (down[0].position - down[1].position).getDistance()
                if (last > 0f) state.zoom = (state.zoom * d / last).coerceIn(1f, PdfReaderState.MAX_ZOOM)
                last = d
                down.forEach { it.consume() }
            }
        } while (event.changes.any { it.pressed })
    }
}

/** The PDF screen's first page drawn, from the screen's start. */
const val FIRST_PAGE = "pdf-first-page"

/** Pages coming into view: how long each waited for its picture, for the
 *  16 ms page-turn budget (logged as `pdf-page-turn <ms> <cached>`, or
 *  `pdf-page-open` for those shown without a scroll). */
object PageTurns {
    fun record(ms: Double, cached: Boolean, turn: Boolean) {
        val what = if (turn) "pdf-page-turn" else "pdf-page-open"
        android.util.Log.i("hearth.timing", "$what ${"%.1f".format(ms)} ${if (cached) "cached" else "drawn"}")
    }
}
