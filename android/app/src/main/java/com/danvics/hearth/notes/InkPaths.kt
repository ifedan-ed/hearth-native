package com.danvics.hearth.notes

import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.util.LruCache
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import com.danvics.hearth.core.InkDrawing
import com.danvics.hearth.core.InkStroke
import com.danvics.hearth.core.inkIsDark
import com.danvics.hearth.core.inkOutline

/**
 * Strokes drawn as Hearth draws them: each one's filled outline from the
 * core (`ink_outline`, the port of the web's perfect-freehand matched
 * point for point), as quadratic curves through the outline's midpoints
 * (the web's `outline`), so a drawing looks the same here, on the web and
 * in any SVG viewer. Strokes never change in place, so a stroke's id with
 * its point count, width and kind names one outline for good: each is
 * asked of the core once.
 */
object InkPaths {
    private val cache = LruCache<String, Path>(4096)

    /** [s]'s outline in drawing units. */
    fun of(s: InkStroke): Path {
        val key = "${s.id}:${s.points.size}:${s.width}:${s.highlighter}"
        cache.get(key)?.let { return it }
        return pathOf(inkOutline(s, false)).also { cache.put(key, it) }
    }

    /** The web's `outline` (quadratic curves through midpoints, closed)
     *  over a flat x, y list. */
    fun pathOf(flat: List<Double>): Path {
        val p = Path()
        val n = flat.size / 2
        if (n < 2) return p
        p.moveTo(flat[0].toFloat(), flat[1].toFloat())
        for (i in 0 until n) {
            val x0 = flat[2 * i]
            val y0 = flat[2 * i + 1]
            val j = (i + 1) % n
            val x1 = flat[2 * j]
            val y1 = flat[2 * j + 1]
            p.quadTo(x0.toFloat(), y0.toFloat(), ((x0 + x1) / 2).toFloat(), ((y0 + y1) / 2).toFloat())
        }
        p.close()
        return p
    }

    /** A stroke's colour as drawn: a near-black ink is drawn in [text]
     *  on a dark page (as the web does), the file keeps it as it was;
     *  highlighters see-through. */
    fun colour(s: InkStroke, dark: Boolean, text: Int): Int {
        val rgb = if (dark && inkIsDark(s.color)) text and 0xFFFFFF else hexRgb(s.color)
        val alpha = if (s.highlighter) 0x59 else 0xFF
        return (alpha shl 24) or rgb
    }

    private fun hexRgb(c: String): Int = c.removePrefix("#").toIntOrNull(16)?.takeIf { c.length == 7 } ?: 0x1D1D1F

    /** Draws [strokes] (highlighters under pens) on [canvas], already
     *  scaled to drawing units. */
    fun draw(canvas: Canvas, strokes: List<InkStroke>, dark: Boolean, text: Int, paint: Paint) {
        paint.style = Paint.Style.FILL
        paint.isAntiAlias = true
        for (pass in 0..1) {
            for (s in strokes) {
                if (s.highlighter != (pass == 0)) continue
                paint.color = colour(s, dark, text)
                canvas.drawPath(of(s), paint)
            }
        }
    }
}

/** A drawing's picture, scaled to [modifier]'s width (its height follows
 *  the drawing's shape). */
@Composable
fun InkPicture(d: InkDrawing, modifier: Modifier) {
    val dark = isSystemInDarkTheme()
    val text = MaterialTheme.colorScheme.onSurface.toArgb()
    val paint = androidx.compose.runtime.remember { Paint() }
    Canvas(modifier) {
        val k = (size.width / d.width).toFloat()
        val c = drawContext.canvas.nativeCanvas
        c.save()
        c.scale(k, k)
        InkPaths.draw(c, d.strokes, dark, text, paint)
        c.restore()
    }
}

/**
 * The drawings last drawn in this process, by src: the page's preview of
 * a drawing shows what was drawn the moment its screen closes, not the
 * file as it was before the save that is still on its way.
 */
object InkSaves {
    private val latest = mutableStateMapOf<String, InkDrawing>()

    /** The drawing as last drawn here, or null (then read from the file). */
    fun latest(src: String): InkDrawing? = latest[src]

    fun keep(src: String, d: InkDrawing) {
        latest[src] = d
    }

    /** The session ended: the next person's drawings are read afresh. */
    fun clear() = latest.clear()
}
