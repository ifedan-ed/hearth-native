package com.danvics.hearth.notes

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Matrix
import android.graphics.Paint
import android.view.MotionEvent
import android.view.View
import android.widget.FrameLayout
import androidx.input.motionprediction.MotionEventPredictor
import androidx.ink.authoring.InProgressStrokeId
import androidx.ink.authoring.InProgressStrokesFinishedListener
import androidx.ink.authoring.InProgressStrokesView
import androidx.ink.brush.Brush
import androidx.ink.brush.StockBrushes
import androidx.ink.strokes.Stroke
import com.danvics.hearth.core.InkPoint
import com.danvics.hearth.core.InkStroke
import com.danvics.hearth.core.inkStrokeId
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min

/** What the drawing view draws with. */
enum class InkTool { Pen, Highlighter, Eraser }

/**
 * Where a drawing is drawn on: a View, because the stroke under the pen
 * is drawn by androidx.ink's [InProgressStrokesView] into the display's
 * front buffer (the lowest latency Android has: the pixels change before
 * the next frame), fed with the motion predictor's guess of where the pen
 * is going. Saved strokes lie beneath in [Dry], drawn from the core's
 * outlines as the web draws them; when a stroke ends it is drawn there
 * and the front buffer's copy is let go a frame later, so it never
 * blinks.
 *
 * Touch, as the web's notes-ink-2: a pen always draws; one finger draws;
 * a second finger ends a finger's stroke and scrolls and zooms; while a
 * pen is down other touches are a palm; a touch as large as a palm never
 * draws. Positions are kept in drawing units (one unit is one CSS pixel
 * at the drawing's natural size), so the file is the web's.
 */
@SuppressLint("ViewConstructor")
class InkCanvasView(context: Context, private val model: InkModel, private val dark: Boolean, private val textColour: Int, paper: Int) :
    FrameLayout(context) {
    var tool = InkTool.Pen
    var colour = "#1d1d1f"
    var penWidth = 3.0

    /** Each finished stroke's ink latency: the median, over its moves, of
     *  the time from the system's input event to the stroke's update handed
     *  to the front buffer (ms). androidx.ink's own presentation times are
     *  restricted to its library group. */
    var onLatency: ((Double) -> Unit)? = null

    private val dry = Dry(context, paper)
    private val wet = InProgressStrokesView(context)
    private val predictor = MotionEventPredictor.newInstance(this)
    private val density = resources.displayMetrics.density

    /** Drawing units to the view's pixels: x * scale + panX. */
    private var zoom = 1f
    private var panX = 0f
    private var panY = 0f

    // The stroke under way: its id in the front buffer, the pointer, its
    // points in drawing units, and whether a pen draws it.
    private var strokeId: InProgressStrokeId? = null
    private var pointer = -1
    private var penDown = false
    private val points = ArrayList<InkPoint>()

    // An erase under way: what it did so far, and the eraser's last place.
    private var erasing: InkOp? = null
    private var eraserAt: Pair<Double, Double>? = null

    // Two fingers: the span and centre they started from.
    private var pinch: FloatArray? = null

    private val latencies = ArrayList<Double>()

    /** Strokes finished here that androidx.ink has not handed back yet
     *  (it hands them off after a pause of its own). */
    private var awaitingHandoff = 0

    /** Nothing of the front buffer is still on its way: the view may go.
     *  (A hand-off arriving after the view had gone took the render thread
     *  down; androidx.ink's flush and debounce settings are restricted to
     *  its library group, so the screen waits for this instead.) */
    val settled: Boolean get() = awaitingHandoff == 0 && !wet.hasUnfinishedStrokes()

    /** Strokes the front buffer finished and still holds (let go a frame
     *  after the dry layer has them, or when the view goes). */
    private val finished = HashSet<InProgressStrokeId>()

    init {
        addView(dry, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
        addView(wet, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
        wet.eagerInit()
        wet.addFinishedStrokesListener(object : InProgressStrokesFinishedListener {
            override fun onStrokesFinished(strokes: Map<InProgressStrokeId, Stroke>) {
                // The dry layer has the stroke from the core's outline by
                // now; the front buffer's copy goes after its next frame.
                val ids = strokes.keys.toSet()
                awaitingHandoff = (awaitingHandoff - ids.size).coerceAtLeast(0)
                finished.addAll(ids)
                dry.postOnAnimation {
                    if (!wet.isAttachedToWindow) return@postOnAnimation
                    wet.removeFinishedStrokes(ids)
                    finished.removeAll(ids)
                }
            }
        })
    }

    /** The scale that fits the drawing's width to the view. */
    private val fit: Float get() = if (model.width > 0 && width0 > 0) width0 / model.width.toFloat() else density
    private var width0 = 0f

    private val scale: Float get() = fit * zoom

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        width0 = w.toFloat()
        clampPan()
        dry.invalidate()
    }

    /** Lets go of the front buffer's strokes (the screen is leaving):
     *  nothing of them is drawn after the view is gone. */
    fun release() {
        wet.cancelUnfinishedStrokes()
        wet.removeFinishedStrokes(finished.toSet())
        finished.clear()
        strokeId = null
    }

    /** The saved strokes changed (an undo, a save's merge): drawn again. */
    fun redraw() = dry.invalidate()

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(e: MotionEvent): Boolean {
        predictor.record(e)
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN -> begin(e, 0)
            MotionEvent.ACTION_POINTER_DOWN -> {
                val i = e.actionIndex
                val pen = isPen(e, i)
                when {
                    // The hand holding a pen rests on the screen.
                    penDown -> Unit
                    pen -> {
                        cancelFingerStroke(e)
                        begin(e, i)
                    }
                    else -> {
                        // A second finger: no drawing; scroll and zoom.
                        cancelFingerStroke(e)
                        endErase()
                        startPinch(e)
                    }
                }
            }
            MotionEvent.ACTION_MOVE -> {
                val p = pinch
                when {
                    p != null && e.pointerCount >= 2 -> movePinch(e, p)
                    strokeId != null -> moveStroke(e)
                    erasing != null -> moveErase(e)
                }
            }
            MotionEvent.ACTION_POINTER_UP -> {
                val id = e.getPointerId(e.actionIndex)
                if (id == pointer && strokeId != null) finish(e) else if (pinch != null && e.pointerCount - 1 < 2) pinch = null
            }
            MotionEvent.ACTION_UP -> {
                if (strokeId != null) finish(e)
                endErase()
                pinch = null
                penDown = false
            }
            MotionEvent.ACTION_CANCEL -> {
                strokeId?.let { wet.cancelStroke(it, e) }
                strokeId = null
                endErase()
                pinch = null
                penDown = false
            }
        }
        return true
    }

    private fun isPen(e: MotionEvent, i: Int): Boolean =
        e.getToolType(i) == MotionEvent.TOOL_TYPE_STYLUS || e.getToolType(i) == MotionEvent.TOOL_TYPE_ERASER

    /** A pointer down: drawing or erasing starts when it may draw. */
    private fun begin(e: MotionEvent, i: Int) {
        val pen = isPen(e, i)
        val contact = max(e.getTouchMajor(i), e.getTouchMinor(i)) / density
        if (!mayDraw(pen, penDown, e.pointerCount, if (pen) 0f else contact)) return
        penDown = pen
        pointer = e.getPointerId(i)
        // A pen's eraser end erases whatever the tool chosen.
        if (tool == InkTool.Eraser || e.getToolType(i) == MotionEvent.TOOL_TYPE_ERASER) {
            erasing = InkOp()
            eraserAt = toUnits(e.getX(i), e.getY(i))
            return
        }
        points.clear()
        add(e.getX(i), e.getY(i), e.getPressure(i), pen)
        latencies.clear()
        strokeId = wet.startStroke(e, pointer, brush(pen))
    }

    /** The front buffer's brush for the tool: androidx.ink's pressure pen
     *  under a pen, its marker under a finger (a finger has no pressure;
     *  the saved outline tapers it as the web does), its highlighter. */
    private fun brush(pen: Boolean): Brush {
        val argb = InkPaths.colour(InkStroke("", colour, penWidth, tool == InkTool.Highlighter, emptyList()), dark, textColour)
        val family = when {
            tool == InkTool.Highlighter -> StockBrushes.highlighter()
            pen -> StockBrushes.pressurePen()
            else -> StockBrushes.marker()
        }
        return Brush.createWithColorIntArgb(family, argb, (penWidth * scale).toFloat(), 0.1f)
    }

    private fun moveStroke(e: MotionEvent) {
        val i = e.findPointerIndex(pointer).takeIf { it >= 0 } ?: return
        val pen = isPen(e, i)
        // Every sample since the last event (the pen reports more often
        // than frames come), so the saved stroke has all of them.
        for (h in 0 until e.historySize) add(e.getHistoricalX(i, h), e.getHistoricalY(i, h), e.getHistoricalPressure(i, h), pen)
        add(e.getX(i), e.getY(i), e.getPressure(i), pen)
        val predicted = predictor.predict()
        try {
            wet.addToStroke(e, pointer, strokeId!!, predicted)
        } finally {
            predicted?.recycle()
        }
        val at = if (android.os.Build.VERSION.SDK_INT >= 34) e.eventTimeNanos else e.eventTime * 1_000_000L
        latencies.add((System.nanoTime() - at) / 1e6)
    }

    /** A point in drawing units, unless it is where the last one is (a
     *  pen at rest repeats itself; the stronger pressure is kept). */
    private fun add(x: Float, y: Float, pressure: Float, pen: Boolean) {
        val (ux, uy) = toUnits(x, y)
        val p = InkPoint(round1(ux), round1(uy), pressureOf(pen, pressure))
        val last = points.lastOrNull()
        if (last != null && last.x == p.x && last.y == p.y) {
            if (p.pressure > last.pressure) points[points.size - 1] = last.copy(pressure = p.pressure)
            return
        }
        points.add(p)
    }

    /** The stroke ends: into the model (one undo step), the drawing grown
     *  when it reaches near its foot, the front buffer's copy finished. */
    private fun finish(e: MotionEvent) {
        val i = e.findPointerIndex(pointer)
        if (i >= 0) add(e.getX(i), e.getY(i), e.getPressure(i), isPen(e, i))
        val id = strokeId ?: return
        strokeId = null
        val stroke = InkStroke(inkStrokeId(), colour, penWidth, tool == InkTool.Highlighter, points.toList())
        model.apply(InkOp(add = listOf(stroke)))
        val foot = points.maxOf { it.y } + penWidth
        if (foot > model.height - GROW_NEAR) model.grow(GROW_BY)
        dry.invalidate()
        awaitingHandoff++
        wet.finishStroke(e, pointer, id)
        if (latencies.isNotEmpty()) onLatency?.invoke(latencies.sorted()[latencies.size / 2])
    }

    /** A finger's stroke under way ends without a mark (a second finger
     *  came: the person scrolls, or rests a palm). */
    private fun cancelFingerStroke(e: MotionEvent) {
        val id = strokeId ?: return
        if (penDown) return
        wet.cancelStroke(id, e)
        strokeId = null
    }

    private fun moveErase(e: MotionEvent) {
        val i = e.findPointerIndex(pointer).takeIf { it >= 0 } ?: return
        val path = ArrayList<Pair<Double, Double>>()
        eraserAt?.let(path::add)
        for (h in 0 until e.historySize) path.add(toUnits(e.getHistoricalX(i, h), e.getHistoricalY(i, h)))
        path.add(toUnits(e.getX(i), e.getY(i)))
        eraserAt = path.last()
        val op = erasePart(model.strokes, path, ERASER_RADIUS, ::inkStrokeId)
        if (op.isEmpty) return
        model.step(op)
        erasing = erasing?.then(op)
        dry.invalidate()
    }

    private fun endErase() {
        erasing?.let(model::endGesture)
        erasing = null
        eraserAt = null
    }

    private fun startPinch(e: MotionEvent) {
        if (e.pointerCount < 2) return
        pinch = floatArrayOf(span(e), (e.getX(0) + e.getX(1)) / 2, (e.getY(0) + e.getY(1)) / 2, zoom, panX, panY)
    }

    /** Two fingers: the drawing follows their centre and their spread
     *  (from fitting the width to four times that). */
    private fun movePinch(e: MotionEvent, p: FloatArray) {
        val cx = (e.getX(0) + e.getX(1)) / 2
        val cy = (e.getY(0) + e.getY(1)) / 2
        val z = (p[3] * span(e) / p[0].coerceAtLeast(1f)).coerceIn(1f, MAX_ZOOM)
        val k = z / p[3]
        // The point under the fingers' first centre stays under their centre.
        panX = cx - (p[1] - p[4]) * k
        panY = cy - (p[2] - p[5]) * k
        zoom = z
        clampPan()
        dry.invalidate()
    }

    private fun span(e: MotionEvent) = hypot(e.getX(0) - e.getX(1), e.getY(0) - e.getY(1))

    /** Keeps the drawing on the screen: no space past its sides or foot. */
    private fun clampPan() {
        val w = (model.width * scale).toFloat()
        val h = (model.height * scale).toFloat()
        panX = panX.coerceIn(min(0f, width0 - w), 0f)
        panY = panY.coerceIn(min(0f, height - h - FOOT_ROOM * density), 0f)
    }

    private fun toUnits(x: Float, y: Float): Pair<Double, Double> = ((x - panX) / scale).toDouble() to ((y - panY) / scale).toDouble()

    private fun round1(v: Double) = Math.round(v * 10) / 10.0

    /** The saved strokes, the page under them and the drawing's foot. */
    private inner class Dry(context: Context, private val paperColour: Int) : View(context) {
        private val paint = Paint()
        private val matrix = Matrix()

        override fun onDraw(canvas: Canvas) {
            canvas.drawColor(paperColour)
            canvas.save()
            matrix.setScale(scale, scale)
            matrix.postTranslate(panX, panY)
            canvas.concat(matrix)
            InkPaths.draw(canvas, model.strokes, dark, textColour, paint)
            canvas.restore()
        }
    }

    companion object {
        /** A stroke this near the drawing's foot (units) grows it... */
        const val GROW_NEAR = 60.0

        /** ...by this much. */
        const val GROW_BY = 200.0

        /** The eraser's reach in drawing units. */
        const val ERASER_RADIUS = 8.0

        const val MAX_ZOOM = 4f

        /** The longest the hand-off is waited for when the screen closes. */
        const val SETTLE_MS = 3000L

        /** Room left under the drawing's foot when scrolled to it (dp). */
        const val FOOT_ROOM = 96f
    }
}
