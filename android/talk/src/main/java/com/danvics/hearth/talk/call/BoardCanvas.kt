package com.danvics.hearth.talk.call

import android.graphics.Paint
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotateRad
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import com.danvics.hearth.core.BoardScene
import com.danvics.hearth.talk.R

/**
 * The call's whiteboard (Hearth's call/Board.tsx; the core's board.rs):
 * the drawing everyone in this room of the call shares, as the web draws
 * it with Excalidraw, scaled to fit a white card. The app shows the board;
 * drawing on it is the web's.
 */
@Composable
fun BoardCanvas(scene: BoardScene, modifier: Modifier) {
    val label = stringResource(R.string.whiteboard)
    val count = scene.shapes.size
    Canvas(
        modifier.clip(RoundedCornerShape(16.dp)).background(Color.White).testTag("call-board")
            .semantics { contentDescription = label; stateDescription = if (count == 1) "1 shape" else "$count shapes" },
    ) {
        val w = maxOf(scene.maxX - scene.minX, 1.0)
        val h = maxOf(scene.maxY - scene.minY, 1.0)
        val pad = 16.dp.toPx().toDouble()
        val k = minOf((size.width - pad * 2) / w, (size.height - pad * 2) / h, 2.0)
        val ox = (size.width - w * k) / 2 - scene.minX * k
        val oy = (size.height - h * k) / 2 - scene.minY * k
        fun at(x: Double, y: Double) = Offset((ox + x * k).toFloat(), (oy + y * k).toFloat())
        for (s in scene.shapes) {
            val tl = at(s.x, s.y)
            val box = Size((s.width * k).toFloat(), (s.height * k).toFloat())
            val stroke = colour(s.stroke) ?: Color.Black
            val line = Stroke(width = maxOf(1.0, s.strokeWidth * k).toFloat(), cap = StrokeCap.Round, join = StrokeJoin.Round)
            rotateRad(s.angle.toFloat(), Offset(tl.x + box.width / 2, tl.y + box.height / 2)) {
                when (s.kind) {
                    "rectangle" -> {
                        colour(s.fill)?.let { drawRoundRect(it, tl, box, CornerRadius((4 * k).toFloat())) }
                        drawRoundRect(stroke, tl, box, CornerRadius((4 * k).toFloat()), style = line)
                    }
                    "ellipse" -> {
                        colour(s.fill)?.let { drawOval(it, tl, box) }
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
                        colour(s.fill)?.let { drawPath(p, it) }
                        drawPath(p, stroke, style = line)
                    }
                    "line", "arrow", "freedraw" -> {
                        val p = Path()
                        s.points.forEachIndexed { i, pt ->
                            val o = at(pt.x, pt.y)
                            if (i == 0) p.moveTo(o.x, o.y) else p.lineTo(o.x, o.y)
                        }
                        drawPath(p, stroke, style = line)
                    }
                    "text" -> {
                        val paint = Paint().apply {
                            isAntiAlias = true
                            color = stroke.toArgb()
                            textSize = maxOf(6.0, s.fontSize * k).toFloat()
                        }
                        drawContext.canvas.nativeCanvas.drawText(s.text, tl.x, tl.y - paint.ascent(), paint)
                    }
                }
            }
        }
    }
}

/** A colour of the board ("#rrggbb", the core's; null for none). */
private fun colour(hex: String): Color? =
    if (hex.length == 7 && hex[0] == '#') hex.substring(1).toLongOrNull(16)?.let { Color(0xFF000000 or it) } else null
