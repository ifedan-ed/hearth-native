package com.danvics.hearth.talk.chat

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.vector.rememberVectorPainter
import androidx.compose.ui.res.vectorResource
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.unit.dp
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.ui.talkColours

/**
 * The chat's wallpaper (approved 2026-12-12, docs/design.md): a calm
 * ground with four soft washes of colour and a scatter of small line
 * doodles (Fluent icons) at low contrast, the same pattern in light and
 * dark and on the iPhone (ChatWallpaper.swift).
 */
@Composable
fun ChatWallpaper(modifier: Modifier) {
    val c = talkColours
    val painters = DOODLES.map { rememberVectorPainter(ImageVector.vectorResource(it)) }
    val filter = remember(c.doodle) { ColorFilter.tint(c.doodle) }
    Box(modifier.background(c.ground)) {
        Canvas(Modifier.matchParentSize()) {
            val spots = listOf(Offset(0.15f, 0.1f), Offset(0.9f, 0.3f), Offset(0.2f, 0.8f), Offset(0.85f, 0.95f))
            for ((i, p) in spots.withIndex()) {
                val centre = Offset(size.width * p.x, size.height * p.y)
                drawCircle(
                    Brush.radialGradient(listOf(c.washes[i], c.washes[i].copy(alpha = 0f)), centre, maxOf(size.width, size.height) * 0.55f),
                    radius = maxOf(size.width, size.height) * 0.55f, center = centre,
                )
            }
            val tile = 78.dp.toPx()
            val side = 24.dp.toPx()
            var n = 0
            var y = 0f
            var row = 0
            while (y < size.height) {
                var x = if (row % 2 == 0) 0f else tile / 2
                while (x < size.width) {
                    // A fixed scatter: the same doodle in the same place every time.
                    val jx = ((n * 37) % 23 - 11).dp.toPx()
                    val jy = ((n * 53) % 19 - 9).dp.toPx()
                    val painter = painters[(n * 7) % painters.size]
                    translate(x + 20.dp.toPx() + jx, y + 20.dp.toPx() + jy) {
                        with(painter) { draw(androidx.compose.ui.geometry.Size(side, side), colorFilter = filter) }
                    }
                    x += tile
                    n++
                }
                y += tile
                row++
            }
        }
    }
}

private val DOODLES = listOf(
    R.drawable.ic_doodle_home, R.drawable.ic_doodle_heart, R.drawable.ic_doodle_star, R.drawable.ic_doodle_sunny,
    R.drawable.ic_doodle_moon, R.drawable.ic_doodle_cloud, R.drawable.ic_doodle_book, R.drawable.ic_doodle_leaf,
    R.drawable.ic_doodle_fire, R.drawable.ic_doodle_mail, R.drawable.ic_doodle_music,
)
