package com.danvics.hearth.notes

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.danvics.hearth.core.InkDrawing
import com.danvics.hearth.core.InkPoint
import com.danvics.hearth.core.InkStroke
import kotlin.math.ceil
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.round

/**
 * A drawing's logic with no views, as Hearth's web keeps it
 * (web/src/screens/notes/ink/strokes.ts): every change is an [InkOp]
 * (strokes taken away, strokes added); a stroke is never changed in place
 * (an erased part leaves new strokes for the pieces), so undo is the op
 * turned round, and a save merges by stroke id with whatever others drew
 * meanwhile (the core's notesSaveInk, told what this device added and
 * erased since its last save).
 */
data class InkOp(val add: List<InkStroke> = emptyList(), val remove: List<InkStroke> = emptyList()) {
    val isEmpty: Boolean get() = add.isEmpty() && remove.isEmpty()

    /** The op that undoes this one. */
    fun inverse() = InkOp(add = remove, remove = add)

    /** The next step of one gesture added to what it did so far, so a
     *  whole erase is one op to undo; a piece the gesture made and then
     *  erased again simply goes from it. */
    fun then(next: InkOp): InkOp {
        val add = add.toMutableList()
        val remove = remove.toMutableList()
        for (s in next.remove) {
            val i = add.indexOfFirst { it.id == s.id }
            if (i >= 0) add.removeAt(i) else remove.add(s)
        }
        add.addAll(next.add)
        return InkOp(add, remove)
    }
}

/** The strokes after [op]: its removals out, its additions drawn last. */
fun List<InkStroke>.after(op: InkOp): List<InkStroke> {
    if (op.isEmpty) return this
    val gone = op.remove.mapTo(HashSet()) { it.id }
    val added = op.add.mapTo(HashSet()) { it.id }
    return filter { it.id !in gone && it.id !in added } + op.add
}

/** The ops done in a drawing, for undo and redo; a new op clears what was
 *  undone; the oldest go past [limit]. */
class InkHistory(private val limit: Int = 300) {
    private val done = ArrayDeque<InkOp>()
    private val undone = ArrayDeque<InkOp>()

    fun push(op: InkOp) {
        if (op.isEmpty) return
        done.addLast(op)
        if (done.size > limit) done.removeFirst()
        undone.clear()
    }

    /** The op that goes back one step, or null. */
    fun undo(): InkOp? = done.removeLastOrNull()?.also { undone.addLast(it) }?.inverse()

    /** The op that goes forward again, or null. */
    fun redo(): InkOp? = undone.removeLastOrNull()?.also { done.addLast(it) }

    val canUndo: Boolean get() = done.isNotEmpty()
    val canRedo: Boolean get() = undone.isNotEmpty()
}

/** A box in the drawing's units. */
data class InkBox(val x0: Double, val y0: Double, val x1: Double, val y1: Double)

/** A stroke's box, its width included. */
fun InkStroke.box(): InkBox {
    var x0 = Double.MAX_VALUE
    var y0 = Double.MAX_VALUE
    var x1 = -Double.MAX_VALUE
    var y1 = -Double.MAX_VALUE
    for (p in points) {
        x0 = min(x0, p.x); x1 = max(x1, p.x); y0 = min(y0, p.y); y1 = max(y1, p.y)
    }
    val r = width / 2
    return InkBox(x0 - r, y0 - r, x1 + r, y1 + r)
}

/** The squared distance from (px, py) to the segment a-b. */
fun dist2(px: Double, py: Double, ax: Double, ay: Double, bx: Double, by: Double): Double {
    val dx = bx - ax
    val dy = by - ay
    val len = dx * dx + dy * dy
    val t = if (len > 0) (((px - ax) * dx + (py - ay) * dy) / len).coerceIn(0.0, 1.0) else 0.0
    val x = ax + t * dx - px
    val y = ay + t * dy - py
    return x * x + y * y
}

/** The eraser's path spread so no two samples are further apart than
 *  half its radius: a quick flick still erases everything it crossed. */
fun samples(path: List<Pair<Double, Double>>, radius: Double): List<Pair<Double, Double>> {
    if (path.size < 2) return path
    val step = max(0.5, radius / 2)
    val out = ArrayList<Pair<Double, Double>>()
    out.add(path[0])
    for (i in 1 until path.size) {
        val (ax, ay) = path[i - 1]
        val (bx, by) = path[i]
        val n = ceil(hypot(bx - ax, by - ay) / step).toInt()
        for (k in 1..n) out.add(ax + (bx - ax) * k / n to ay + (by - ay) * k / n)
    }
    return out
}

/** Whether [s] passes within the eraser's reach of a sample. */
private fun near(s: InkStroke, pts: List<Pair<Double, Double>>, radius: Double): Boolean {
    val b = s.box()
    val r = radius + s.width / 2
    val r2 = r * r
    for ((x, y) in pts) {
        if (x < b.x0 - radius || x > b.x1 + radius || y < b.y0 - radius || y > b.y1 + radius) continue
        if (s.points.size == 1) {
            val p = s.points[0]
            if ((p.x - x) * (p.x - x) + (p.y - y) * (p.y - y) <= r2) return true
            continue
        }
        for (i in 1 until s.points.size) {
            val a = s.points[i - 1]
            val c = s.points[i]
            if (dist2(x, y, a.x, a.y, c.x, c.y) <= r2) return true
        }
    }
    return false
}

/** The stroke eraser: every stroke the path touches goes whole. */
fun eraseWhole(strokes: List<InkStroke>, path: List<Pair<Double, Double>>, radius: Double): InkOp {
    val pts = samples(path, radius)
    return InkOp(remove = strokes.filter { near(it, pts, radius) })
}

/**
 * The eraser that cuts: only the part of a stroke under the eraser goes,
 * and what is left either side becomes strokes of their own (new ids;
 * the same colour, width and pressure). Points are added inside a segment
 * the eraser crosses, so the cut is as wide as the eraser. A lone point
 * left by a cut is a speck and goes, unless the stroke was a dot.
 */
fun erasePart(strokes: List<InkStroke>, path: List<Pair<Double, Double>>, radius: Double, newId: () -> String): InkOp {
    val pts = samples(path, radius)
    val add = ArrayList<InkStroke>()
    val remove = ArrayList<InkStroke>()
    for (s in strokes) {
        if (!near(s, pts, radius)) continue
        val r = radius + s.width / 2
        val r2 = r * r
        fun hit(x: Double, y: Double) = pts.any { (ex, ey) -> (ex - x) * (ex - x) + (ey - y) * (ey - y) <= r2 }
        val dense = ArrayList<InkPoint>()
        dense.add(s.points[0])
        for (i in 1 until s.points.size) {
            val a = s.points[i - 1]
            val b = s.points[i]
            val len = hypot(b.x - a.x, b.y - a.y)
            val crossed = pts.any { (ex, ey) -> dist2(ex, ey, a.x, a.y, b.x, b.y) <= r2 }
            val n = if (crossed) floor(len / max(0.5, radius / 4)).toInt() else 0
            for (k in 1 until n) {
                val t = k.toDouble() / n
                dense.add(InkPoint(round1(a.x + (b.x - a.x) * t), round1(a.y + (b.y - a.y) * t), round2(a.pressure + (b.pressure - a.pressure) * t)))
            }
            dense.add(b)
        }
        val pieces = ArrayList<List<InkPoint>>()
        var cur = ArrayList<InkPoint>()
        for (p in dense) {
            if (hit(p.x, p.y)) {
                if (cur.isNotEmpty()) pieces.add(cur)
                cur = ArrayList()
            } else {
                cur.add(p)
            }
        }
        if (cur.isNotEmpty()) pieces.add(cur)
        remove.add(s)
        for (p in pieces) {
            if (p.size < 2 && s.points.size > 1) continue
            add.add(s.copy(id = newId(), points = p))
        }
    }
    return InkOp(add, remove)
}

private fun round1(v: Double) = round(v * 10) / 10
private fun round2(v: Double) = round(v * 100) / 100

/** A pointer's pressure as a point keeps it: a pen's own (a floor so the
 *  lightest touch leaves a line; never exactly 0.5, which reads as "no
 *  pressure"), 0.5 for a finger. */
fun pressureOf(pen: Boolean, pressure: Float): Double {
    if (!pen || pressure <= 0f) return 0.5
    val p = round2(pressure.toDouble().coerceIn(0.05, 1.0))
    return if (p == 0.5) 0.51 else p
}

/**
 * Who may draw (palm rejection, as Saber and the web have it): a pen
 * always; while a pen is down nothing else (the hand holding it rests on
 * the screen); one finger draws unless a second has come (two fingers
 * scroll and zoom) or the touch is as large as a palm.
 */
fun mayDraw(pen: Boolean, penDown: Boolean, touches: Int, contactDp: Float): Boolean = when {
    pen -> true
    penDown -> false
    else -> touches <= 1 && contactDp < PALM_DP
}

/** The contact size (its larger side, dp) from which a touch is a palm
 *  (the web's 44 CSS pixels; a fingertip is 10 to 20). */
const val PALM_DP = 44f

/**
 * An open drawing: its strokes and size, undo and redo, and what this
 * device added and erased since the last save (the merge's input).
 */
class InkModel(drawing: InkDrawing) {
    var width by mutableStateOf(drawing.width)
        private set
    var height by mutableStateOf(drawing.height)
        private set
    var strokes by mutableStateOf(drawing.strokes)
        private set

    /** Grows with every change (the screen saves a moment after it stops). */
    var changes by mutableIntStateOf(0)
        private set

    private val history = InkHistory()
    var canUndo by mutableStateOf(false)
        private set
    var canRedo by mutableStateOf(false)
        private set

    private val added = LinkedHashSet<String>()
    private val erased = LinkedHashSet<String>()

    /** The drawing grew since the last save. */
    private var grown = false

    /** [op] done by the person (one undo step). */
    fun apply(op: InkOp) {
        if (op.isEmpty) return
        history.push(op)
        land(op)
    }

    /** A step of a gesture under way (an erase): drawn now, undone with
     *  the gesture's other steps once it ends ([endGesture]). */
    fun step(op: InkOp) = land(op)

    /** The gesture [whole] ended: one undo step for all of it. */
    fun endGesture(whole: InkOp) = history.push(whole)

    fun undo() = history.undo()?.let(::land)

    fun redo() = history.redo()?.let(::land)

    private fun land(op: InkOp) {
        strokes = strokes.after(op)
        for (s in op.add) {
            added.add(s.id)
            erased.remove(s.id)
        }
        for (s in op.remove) if (!added.remove(s.id)) erased.add(s.id)
        canUndo = history.canUndo
        canRedo = history.canRedo
        changes++
    }

    /** Taller by [by] units (a stroke near the foot: room below it). */
    fun grow(by: Double) {
        height += by
        grown = true
        changes++
    }

    /** The drawing as it is now. */
    fun drawing() = InkDrawing(width, height, strokes)

    /** What a save sends: the drawing, and the ids added and erased since
     *  the last save (taken: a failed save hands them back). */
    fun takeChanges(): Triple<InkDrawing, List<String>, List<String>> {
        val t = Triple(drawing(), added.toList(), erased.toList())
        added.clear()
        erased.clear()
        grown = false
        return t
    }

    /** A save failed: its changes go with the next one. */
    fun giveBack(a: List<String>, e: List<String>) {
        added.addAll(a)
        erased.addAll(e)
        grown = true
    }

    /** The drawing as the save wrote it (others' strokes merged in),
     *  keeping what was drawn and erased here while the save was on its
     *  way. */
    fun saved(written: InkDrawing) {
        val mine = strokes.filter { it.id in added }
        val goneSince = erased
        strokes = written.strokes.filter { it.id !in goneSince && it.id !in added } + mine
        height = max(height, written.height)
        width = written.width
    }

    /** Whether there is anything not saved. */
    val unsaved: Boolean get() = added.isNotEmpty() || erased.isNotEmpty() || grown
}
