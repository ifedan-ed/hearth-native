package com.danvics.hearth.pdf

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import com.danvics.hearth.core.PdfGlyphRange
import com.danvics.hearth.core.PdfLinkGo
import com.danvics.hearth.core.PdfPoint
import com.danvics.hearth.core.PdfQuad
import com.danvics.hearth.core.PdfRect
import com.danvics.hearth.core.PdfShape
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

/**
 * What a tool is doing on a page before it becomes an edit: the stroke
 * being drawn, the shape being dragged, the text being selected. Drawn
 * over the page at once (the core's edit and the page drawn again follow
 * when the finger lifts), so the hand never waits for the engine.
 */
@Stable
class Wet {
    /** The page the gesture is on. */
    var page by mutableStateOf(-1)
    /** The pen's stroke, in points. */
    var stroke by mutableStateOf<List<PdfPoint>>(emptyList())
    /** A shape's drag, from and to, in points. */
    var drag by mutableStateOf<Pair<PdfPoint, PdfPoint>?>(null)
    /** The highlighter's selection so far. */
    var selection by mutableStateOf<List<PdfQuad>>(emptyList())

    fun clear() {
        page = -1
        stroke = emptyList()
        drag = null
        selection = emptyList()
    }
}

/** A point of the page box in points, from pixels at [scale]. */
private fun Offset.points(scale: Float) = PdfPoint((x / scale).toDouble(), (y / scale).toDouble())

/**
 * The page's input for the tool in hand. Read and Fill take taps only
 * (scrolling stays the list's); the drawing tools take the drag.
 * [askText] asks for a text box's words (the screen's dialog); [onLink]
 * follows a link tapped in Read or Fill.
 */
fun Modifier.pageTools(
    model: PdfModel,
    wet: Wet,
    page: Int,
    scale: Float,
    scope: CoroutineScope,
    askText: (page: Int, at: PdfPoint) -> Unit,
    onLink: (PdfLinkGo) -> Unit = {},
): Modifier = when (model.tool) {
    // A field first, then a link (a place in the file, the web or mail).
    Tool.Read, Tool.Fill -> pointerInput(model.tool, page, scale) {
        detectTapGestures { at ->
            val p = at.points(scale)
            val f = if (model.editable) model.fieldAt(page, p) else null
            if (f != null) model.goToField(f) else model.linkAt(page, p)?.let(onLink)
        }
    }
    Tool.Text -> pointerInput(model.tool, page, scale) {
        detectTapGestures { at -> askText(page, at.points(scale)) }
    }
    Tool.Tick, Tool.Cross, Tool.Dot -> pointerInput(model.tool, page, scale) {
        detectTapGestures { at -> model.tool.mark?.let { model.markBox(page, at.points(scale), it) } }
    }
    Tool.Eraser -> pointerInput(model.tool, page, scale) {
        var last: PdfPoint? = null
        val rub = { p: PdfPoint ->
            val l = last
            if (l == null || hypot(p.x - l.x, p.y - l.y) > PdfModel.ERASER_REACH * 2) {
                last = p
                model.erase(page, p)
            }
        }
        detectDragGestures(onDragStart = { rub(it.points(scale)) }, onDragEnd = { last = null }) { change, _ ->
            rub(change.position.points(scale))
        }
    }.pointerInput("tap", page, scale) {
        detectTapGestures { at -> model.erase(page, at.points(scale)) }
    }
    Tool.Pen -> pointerInput(model.tool, page, scale) {
        detectDragGestures(
            onDragStart = { wet.page = page; wet.stroke = listOf(it.points(scale)) },
            onDragEnd = {
                val s = wet.stroke
                if (s.isNotEmpty()) model.ink(page, listOf(s))
                wet.clear()
            },
            onDragCancel = { wet.clear() },
        ) { change, _ -> wet.stroke = wet.stroke + change.position.points(scale) }
    }
    Tool.Rectangle, Tool.Oval, Tool.Line, Tool.Arrow -> pointerInput(model.tool, page, scale) {
        detectDragGestures(
            onDragStart = { wet.page = page; wet.drag = it.points(scale) to it.points(scale) },
            onDragEnd = {
                wet.drag?.let { (a, b) -> shapeOf(model.tool, a, b)?.let { model.shape(page, it) } }
                wet.clear()
            },
            onDragCancel = { wet.clear() },
        ) { change, _ -> wet.drag = wet.drag?.let { it.first to change.position.points(scale) } }
    }
    Tool.Highlighter -> pointerInput(model.tool, page, scale) {
        var start: UInt? = null
        var range: PdfGlyphRange? = null
        detectDragGestures(
            onDragStart = { at ->
                wet.page = page
                scope.launch { start = model.glyphAt(page, at.points(scale)) }
            },
            onDragEnd = {
                range?.let { model.highlight(page, it) }
                start = null
                range = null
                wet.clear()
            },
            onDragCancel = { wet.clear() },
        ) { change, _ ->
            val p = change.position.points(scale)
            scope.launch {
                val a = start ?: return@launch
                val b = model.glyphAt(page, p) ?: return@launch
                val r = PdfGlyphRange(minOf(a, b), maxOf(a, b) + 1u)
                range = r
                wet.selection = model.quads(page, r)
            }
        }
    }
}

/** The shape a drag from [a] to [b] makes with [tool]; none when it is a
 *  tap (too small to be meant). */
fun shapeOf(tool: Tool, a: PdfPoint, b: PdfPoint): PdfShape? {
    if (hypot(b.x - a.x, b.y - a.y) < MIN_SHAPE) return null
    val box = PdfRect(min(a.x, b.x), min(a.y, b.y), max(a.x, b.x), max(a.y, b.y))
    return when (tool) {
        Tool.Rectangle -> PdfShape.Rectangle(box)
        Tool.Oval -> PdfShape.Oval(box)
        Tool.Line -> PdfShape.Line(a, b)
        Tool.Arrow -> PdfShape.Arrow(a, b)
        else -> null
    }
}

/** A drag shorter than this (points) is not a shape. */
private const val MIN_SHAPE = 4.0

/** What is drawn over a page: search hits, the field being filled, and
 *  the tool's work in progress. */
@Composable
fun BoxScope.PageMarks(model: PdfModel, wet: Wet, page: Int, scale: Float, accent: Color) {
    val hits = model.hits.filter { it.page.toInt() == page }
    val current = model.hit
    val field = model.field?.let { model.fieldOrder.getOrNull(it) }
    val fieldsShown = model.tool == Tool.Fill
    Canvas(Modifier.matchParentSize()) {
        for (h in hits) {
            val on = h == current
            for (q in h.quads) quad(q, scale, if (on) Color(0x99FF9500) else Color(0x44FFD400))
        }
        if (fieldsShown || field != null) {
            for (f in model.fieldOrder) {
                for (w in f.widgets) {
                    if (w.page.toInt() != page) continue
                    val on = f == field
                    if (!fieldsShown && !on) continue
                    val r = w.rect
                    val tl = Offset((r.x0 * scale).toFloat(), (r.y0 * scale).toFloat())
                    val size = Size(((r.x1 - r.x0) * scale).toFloat(), ((r.y1 - r.y0) * scale).toFloat())
                    drawRect(accent.copy(alpha = if (on) 0.18f else 0.08f), tl, size)
                    drawRect(accent.copy(alpha = if (on) 1f else 0.5f), tl, size, style = Stroke(if (on) 2 * density else density))
                }
            }
        }
        if (wet.page == page) {
            val colour = model.ink.color()
            if (wet.stroke.size > 1) {
                val path = Path()
                wet.stroke.forEachIndexed { i, p ->
                    val o = Offset((p.x * scale).toFloat(), (p.y * scale).toFloat())
                    if (i == 0) path.moveTo(o.x, o.y) else path.lineTo(o.x, o.y)
                }
                drawPath(path, colour, style = Stroke((PdfModel.PEN_WIDTH * scale).toFloat()))
            }
            wet.drag?.let { (a, b) -> wetShape(model.tool, a, b, scale, colour) }
            for (q in wet.selection) quad(q, scale, model.marker.color().copy(alpha = 0.45f))
        }
    }
}

private fun DrawScope.quad(q: PdfQuad, scale: Float, colour: Color) {
    val path = Path().apply {
        moveTo((q.topLeft.x * scale).toFloat(), (q.topLeft.y * scale).toFloat())
        lineTo((q.topRight.x * scale).toFloat(), (q.topRight.y * scale).toFloat())
        lineTo((q.bottomRight.x * scale).toFloat(), (q.bottomRight.y * scale).toFloat())
        lineTo((q.bottomLeft.x * scale).toFloat(), (q.bottomLeft.y * scale).toFloat())
        close()
    }
    drawPath(path, colour)
}

private fun DrawScope.wetShape(tool: Tool, a: PdfPoint, b: PdfPoint, scale: Float, colour: Color) {
    val pa = Offset((a.x * scale).toFloat(), (a.y * scale).toFloat())
    val pb = Offset((b.x * scale).toFloat(), (b.y * scale).toFloat())
    val tl = Offset(min(pa.x, pb.x), min(pa.y, pb.y))
    val size = Size(kotlin.math.abs(pb.x - pa.x), kotlin.math.abs(pb.y - pa.y))
    val stroke = Stroke((PdfModel.SHAPE_WIDTH * scale).toFloat())
    when (tool) {
        Tool.Rectangle -> drawRect(colour, tl, size, style = stroke)
        Tool.Oval -> drawOval(colour, tl, size, style = stroke)
        Tool.Line, Tool.Arrow -> drawLine(colour, pa, pb, stroke.width)
        else -> Unit
    }
}

/** The colour as Compose draws it. */
fun InkColour.color() = Color(red, green, blue)
