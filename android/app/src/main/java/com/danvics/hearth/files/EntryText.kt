package com.danvics.hearth.files

import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.util.Locale

/**
 * How a row's size and date read: the web's own forms (web/src/screens/
 * files/paths.ts: 1024-based units, one decimal under 10), and the
 * locale's medium date.
 */
object EntryText {
    private val units = arrayOf("B", "KB", "MB", "GB", "TB")

    /** `48.2 KB`, `182 MB`. */
    fun size(bytes: Long, locale: Locale = Locale.getDefault()): String {
        if (bytes < 1024) return "$bytes B"
        var v = bytes.toDouble()
        var i = 0
        while (v >= 1024 && i < units.size - 1) {
            v /= 1024
            i++
        }
        val n = if (v < 10) String.format(locale, "%.1f", v) else Math.round(v).toString()
        return "$n ${units[i]}"
    }

    /** The formatter of the last locale and zone asked for: rows ask for
     *  the same one thousands of times, and making one is not cheap. */
    @Volatile private var dates: Triple<Locale, ZoneId, DateTimeFormatter>? = null

    /** The day of a change, in the locale's medium form (`28 Nov 2026`). */
    fun date(mtimeMs: Long, locale: Locale = Locale.getDefault(), zone: ZoneId = ZoneId.systemDefault()): String {
        val d = dates?.takeIf { it.first == locale && it.second == zone }
            ?: Triple(locale, zone, DateTimeFormatter.ofLocalizedDate(FormatStyle.MEDIUM).withLocale(locale).withZone(zone)).also { dates = it }
        return d.third.format(Instant.ofEpochMilli(mtimeMs))
    }
}
