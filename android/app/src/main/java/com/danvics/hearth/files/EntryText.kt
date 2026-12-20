package com.danvics.hearth.files

import java.time.Instant
import java.time.ZoneId
import java.time.chrono.IsoChronology
import java.time.format.DateTimeFormatter
import java.time.format.DateTimeFormatterBuilder
import java.time.format.FormatStyle
import java.util.Locale

/**
 * How a row's size and date read: the web's own forms (web/src/screens/
 * files/paths.ts: 1024-based units, one decimal under 10), and the
 * locale's medium date (without this year's year).
 */
object EntryText {
    private val units = arrayOf("B", "KB", "MB", "GB", "TB")

    /** Initial selection in Rename, in the UTF-16 offsets the text field uses. */
    fun renameEnd(name: String, isDir: Boolean): Int {
        val dot = name.lastIndexOf('.')
        return if (!isDir && !name.startsWith('.') && dot in 1 until name.lastIndex) dot else name.length
    }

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

    /** The two formatters (this year's, other years') of the last locale
     *  and zone asked for: rows ask for the same ones thousands of times,
     *  and making one is not cheap. */
    private class Dates(val locale: Locale, val zone: ZoneId, val full: DateTimeFormatter, val thisYear: DateTimeFormatter)
    @Volatile private var dates: Dates? = null

    /** The day of a change, in the locale's medium form (`28 Nov 2026`),
     *  without the year when it is this year's (`28 Nov`), as Google's
     *  Files and Gmail write it. */
    fun date(
        mtimeMs: Long,
        locale: Locale = Locale.getDefault(),
        zone: ZoneId = ZoneId.systemDefault(),
        now: Instant = Instant.now(),
    ): String {
        val d = dates?.takeIf { it.locale == locale && it.zone == zone } ?: makeDates(locale, zone).also { dates = it }
        val at = Instant.ofEpochMilli(mtimeMs)
        val sameYear = at.atZone(zone).year == now.atZone(zone).year
        return (if (sameYear) d.thisYear else d.full).format(at)
    }

    private fun makeDates(locale: Locale, zone: ZoneId): Dates {
        val medium = DateTimeFormatterBuilder.getLocalizedDateTimePattern(FormatStyle.MEDIUM, null, IsoChronology.INSTANCE, locale)
        return Dates(
            locale, zone,
            DateTimeFormatter.ofPattern(medium, locale).withZone(zone),
            DateTimeFormatter.ofPattern(withoutYear(medium), locale).withZone(zone),
        )
    }

    /** A date pattern with its year taken out, and the separators left
     *  hanging by it (`MMM d, y` to `MMM d`, `y/MM/dd` to `MM/dd`). */
    internal fun withoutYear(pattern: String): String =
        pattern.replace(Regex("[\\s,]*y+[.年]?"), "").trim { it.isWhitespace() || it in ",/-." }
}
