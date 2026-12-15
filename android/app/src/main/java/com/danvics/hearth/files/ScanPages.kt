package com.danvics.hearth.files

import java.io.File

/**
 * A part of a page kept by a crop, as fractions of the page as turned
 * (0 to 1 from the left and the top): the whole page by default.
 */
data class Crop(val left: Float = 0f, val top: Float = 0f, val right: Float = 1f, val bottom: Float = 1f) {
    /** Nothing is cut off. */
    val whole: Boolean get() = left <= 0f && top <= 0f && right >= 1f && bottom >= 1f

    /** The same part after the page turns a quarter clockwise: what was
     *  the left edge is now the top. */
    fun turned(): Crop = Crop(left = 1f - bottom, top = left, right = 1f - top, bottom = right)

    /** Edges kept inside the page, at least [MIN] apart. */
    fun clamped(): Crop {
        val l = left.coerceIn(0f, 1f - MIN)
        val t = top.coerceIn(0f, 1f - MIN)
        return Crop(l, t, right.coerceIn(l + MIN, 1f), bottom.coerceIn(t + MIN, 1f))
    }

    companion object {
        /** The smallest part a crop keeps (a tenth of the page). */
        const val MIN = 0.1f
    }
}

/**
 * One page of a scan as arranged: its picture as the scanner made it,
 * the quarter turns clockwise asked for (0 to 3), and the part kept.
 * [id] stays with the page through moves (the grid's key).
 */
data class ScanPage(val id: Long, val file: File, val turns: Int = 0, val crop: Crop = Crop()) {
    /** Turned or cropped: its picture is made again when saved. */
    val changed: Boolean get() = turns != 0 || !crop.whole
}

/**
 * A scan's pages and what the arrange grid does to them: reorder, turn,
 * crop, delete, add more. Plain values, no Android: the grid draws it and
 * the JVM tests check it.
 */
class ScanPages(pages: List<File> = emptyList()) {
    private var next = 0L

    /** The pages in order. */
    var pages: List<ScanPage> = pages.map { ScanPage(next++, it) }
        private set

    /** More pages at the end (Add pages). */
    fun add(files: List<File>) {
        pages = pages + files.map { ScanPage(next++, it) }
    }

    /** The page at [from] moved to [to] (the grid's drag). */
    fun move(from: Int, to: Int) {
        if (from == to || from !in pages.indices || to !in pages.indices) return
        pages = pages.toMutableList().apply { add(to, removeAt(from)) }
    }

    /** The page [id] turned a quarter clockwise, its crop with it. */
    fun turn(id: Long) = update(id) { it.copy(turns = (it.turns + 1) % 4, crop = it.crop.turned()) }

    /** The page [id] cropped to [crop]. */
    fun crop(id: Long, crop: Crop) = update(id) { it.copy(crop = crop.clamped()) }

    /** The page [id] taken out. */
    fun delete(id: Long) {
        pages = pages.filter { it.id != id }
    }

    /** Where page [id] is, or -1. */
    fun indexOf(id: Long): Int = pages.indexOfFirst { it.id == id }

    private fun update(id: Long, change: (ScanPage) -> ScanPage) {
        pages = pages.map { if (it.id == id) change(it) else it }
    }
}
