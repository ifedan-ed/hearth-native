package com.danvics.hearth.reader

import android.content.Context
import androidx.core.content.edit
import org.readium.r2.navigator.epub.EpubPreferences
import org.readium.r2.navigator.preferences.Theme

/**
 * The reader's page as the person set it on this device (Aa): the theme,
 * the text size, and scroll or pages (scroll, as the web reads by
 * default), kept in SharedPreferences "reader". Until the person picks a
 * size ([ownSize] null) the text follows the system's font size
 * ([systemScale]), as the web follows the browser's zoom.
 */
data class ReaderLook(
    val theme: String,
    val ownSize: Double? = null,
    val scroll: Boolean = true,
    val systemScale: Double = 1.0,
) {
    /** The text size shown: the person's, or the system's. */
    val size: Double get() = ownSize ?: systemScale.coerceIn(MIN, MAX)

    /** Readium's preferences for it ([dark]: the system's dark mode, for
     *  the theme that follows the system). */
    fun preferences(dark: Boolean) = EpubPreferences(
        theme = when (theme) {
            LIGHT -> Theme.LIGHT
            SEPIA -> Theme.SEPIA
            DARK -> Theme.DARK
            else -> if (dark) Theme.DARK else Theme.LIGHT
        },
        fontSize = size,
        scroll = scroll,
    )

    /** One step larger or smaller, within the sizes offered. */
    fun bigger() = copy(ownSize = (size + STEP).coerceAtMost(MAX))
    fun smaller() = copy(ownSize = (size - STEP).coerceAtLeast(MIN))

    fun save(context: Context) {
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE).edit {
            putString("theme", theme)
            if (ownSize != null) putFloat("size", ownSize.toFloat()) else remove("size")
            putBoolean("scroll", scroll)
        }
    }

    companion object {
        const val AUTO = "auto"
        const val LIGHT = "light"
        const val SEPIA = "sepia"
        const val DARK = "dark"
        const val MIN = 0.75
        const val MAX = 2.5
        const val STEP = 0.125
        private const val FILE = "reader"

        fun of(context: Context): ReaderLook {
            val p = context.getSharedPreferences(FILE, Context.MODE_PRIVATE)
            return ReaderLook(
                theme = p.getString("theme", AUTO) ?: AUTO,
                ownSize = if (p.contains("size")) p.getFloat("size", 1f).toDouble() else null,
                scroll = p.getBoolean("scroll", true),
                systemScale = context.resources.configuration.fontScale.toDouble(),
            )
        }
    }
}
