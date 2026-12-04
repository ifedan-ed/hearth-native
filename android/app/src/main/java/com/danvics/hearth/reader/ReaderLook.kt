package com.danvics.hearth.reader

import android.content.Context
import androidx.core.content.edit
import org.readium.r2.navigator.epub.EpubPreferences
import org.readium.r2.navigator.preferences.Theme

/** The reader's page as the person set it on this device (Aa): the
 *  theme and the text size, kept in SharedPreferences "reader". */
data class ReaderLook(val theme: String, val size: Double) {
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
    )

    /** One step larger or smaller, within the sizes offered. */
    fun bigger() = copy(size = (size + STEP).coerceAtMost(MAX))
    fun smaller() = copy(size = (size - STEP).coerceAtLeast(MIN))

    fun save(context: Context) {
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE).edit {
            putString("theme", theme)
            putFloat("size", size.toFloat())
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
            return ReaderLook(p.getString("theme", AUTO) ?: AUTO, p.getFloat("size", 1f).toDouble())
        }
    }
}
