package com.danvics.hearth.talk.call

import android.graphics.Bitmap
import android.graphics.Paint
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Canvas
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.drawscope.CanvasDrawScope
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotateRad
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import com.danvics.hearth.core.BoardPoint
import com.danvics.hearth.core.BoardScene
import com.danvics.hearth.core.BoardShape
import java.io.File

/** Where the board lies on the screen: [scale] pixels to one of its units,
 *  its origin at [offset]. */
data class BoardPlace(val scale: Float = 1f, val offset: Offset = Offset.Zero) {
    fun board(p: Offset) = BoardPoint(((p.x - offset.x) / scale).toDouble(), ((p.y - offset.y) / scale).toDouble())

    /** Moved with two fingers, [from] to [to] between them, [zoom] further apart. */
    fun moved(from: Offset, to: Offset, zoom: Float, density: Float): BoardPlace {
        val k = (scale * zoom).coerceIn(LEAST * density, MOST * density)
        return BoardPlace(k, to - (from - offset) * (k / scale))
    }

    companion object {
        /** The web's furthest and nearest (Excalidraw's zoom). */
        private const val LEAST = 0.1f
        private const val MOST = 30f

        /** The whole drawing in [size], never larger than it is; an empty
         *  board from its origin, one unit a dp as the web's is a pixel. */
        fun whole(scene: BoardScene?, size: Size, density: Float): BoardPlace {
            if (scene == null || scene.shapes.isEmpty()) return BoardPlace(density)
            val w = maxOf(scene.maxX - scene.minX, 1.0).toFloat()
            val h = maxOf(scene.maxY - scene.minY, 1.0).toFloat()
            val pad = 32 * density
            val k = minOf((size.width - pad) / w, (size.height - pad) / h, density).coerceAtLeast(LEAST * density)
            return BoardPlace(k, Offset((size.width - w * k) / 2 - scene.minX.toFloat() * k, (size.height - h * k) / 2 - scene.minY.toFloat() * k))
        }
    }
}

/**
 * Draws shapes of the call's whiteboard (Hearth's call/Board.tsx; the
 * core's board.rs) as the web draws them with Excalidraw, in the dark
 * board's colours when [dark].
 */
fun DrawScope.drawBoard(shapes: List<BoardShape>, place: BoardPlace, dark: Boolean) {
    val k = place.scale
    fun at(p: BoardPoint) = Offset(p.x.toFloat() * k + place.offset.x, p.y.toFloat() * k + place.offset.y)
    fun path(points: List<BoardPoint>) = Path().apply {
        points.forEachIndexed { i, pt -> at(pt).let { if (i == 0) moveTo(it.x, it.y) else lineTo(it.x, it.y) } }
    }
    for (s in shapes) {
        val tl = at(BoardPoint(s.x, s.y))
        val box = Size(s.width.toFloat() * k, s.height.toFloat() * k)
        val stroke = colour(if (dark) s.strokeDark else s.stroke) ?: if (dark) Color.White else Color.Black
        val fill = colour(if (dark) s.fillDark else s.fill)
        val line = Stroke(maxOf(1f, s.strokeWidth.toFloat() * k), cap = StrokeCap.Round, join = StrokeJoin.Round)
        rotateRad(s.angle.toFloat(), Offset(tl.x + box.width / 2, tl.y + box.height / 2)) {
            when (s.kind) {
                "rectangle" -> {
                    fill?.let { drawRoundRect(it, tl, box, CornerRadius(4 * k)) }
                    drawRoundRect(stroke, tl, box, CornerRadius(4 * k), style = line)
                }
                "ellipse" -> {
                    fill?.let { drawOval(it, tl, box) }
                    drawOval(stroke, tl, box, style = line)
                }
                "diamond" -> {
                    val p = Path().apply {
                        moveTo(tl.x + box.width / 2, tl.y)
                        lineTo(tl.x + box.width, tl.y + box.height / 2)
                        lineTo(tl.x + box.width / 2, tl.y + box.height)
                        lineTo(tl.x, tl.y + box.height / 2)
                        close()
                    }
                    fill?.let { drawPath(p, it) }
                    drawPath(p, stroke, style = line)
                }
                "line", "arrow", "freedraw" -> {
                    drawPath(path(s.points), stroke, style = line)
                    s.heads.forEach { drawPath(path(it), stroke, style = line) }
                }
                "text" -> {
                    val paint = Paint().apply {
                        isAntiAlias = true
                        color = stroke.toArgb()
                        textSize = s.fontSize.toFloat() * k
                    }
                    s.text.split('\n').forEachIndexed { i, words ->
                        drawContext.canvas.nativeCanvas.drawText(words, tl.x, tl.y + i * LINE_HEIGHT * paint.textSize - paint.ascent(), paint)
                    }
                }
            }
        }
    }
}

/** The whole drawing as a PNG file in [dir], on white with a little room
 *  round it, as the web's Save makes it: its path. */
fun boardPicture(scene: BoardScene, dir: File): String {
    val w = (scene.maxX - scene.minX).toFloat() + 2 * ROOM
    val h = (scene.maxY - scene.minY).toFloat() + 2 * ROOM
    // Twice the size, so words read well; a wide board fits a picture.
    val k = minOf(2f, LARGEST / maxOf(w, h))
    val image = ImageBitmap((w * k).toInt().coerceAtLeast(1), (h * k).toInt().coerceAtLeast(1))
    val size = Size(image.width.toFloat(), image.height.toFloat())
    CanvasDrawScope().draw(Density(1f), LayoutDirection.Ltr, Canvas(image), size) {
        drawRect(Color.White)
        drawBoard(scene.shapes, BoardPlace(k, Offset((ROOM - scene.minX.toFloat()) * k, (ROOM - scene.minY.toFloat()) * k)), dark = false)
    }
    val file = File.createTempFile("board", ".png", dir)
    file.outputStream().use { image.asAndroidBitmap().compress(Bitmap.CompressFormat.PNG, 100, it) }
    return file.path
}

private const val ROOM = 16f
private const val LARGEST = 4096f
/** Excalidraw's, for its own hand. */
private const val LINE_HEIGHT = 1.25f

/** A colour of the board ("#rrggbb", the core's; null for none). */
internal fun colour(hex: String): Color? =
    if (hex.length == 7 && hex[0] == '#') hex.substring(1).toLongOrNull(16)?.let { Color(0xFF000000 or it) } else null
