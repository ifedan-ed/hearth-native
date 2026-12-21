package com.danvics.hearth.notes

import com.danvics.hearth.core.NoteGroup
import com.danvics.hearth.core.NoteRow
import com.danvics.hearth.core.NoteStamp
import java.time.Instant
import java.time.Month
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.time.format.TextStyle
import java.util.Locale

/**
 * How a list writes its notes, as Apple Notes does: rows grouped under
 * Pinned, Today, Previous 7 Days, Previous 30 Days, this year's months and
 * earlier years (the core decides each row's group and how its time is
 * written: the time today, the weekday this week, the date before).
 */
object NoteText {
    /** [rows] (in the core's order) cut into their groups, in order. */
    fun groups(rows: List<NoteRow>): List<Pair<NoteGroup, List<NoteRow>>> {
        val out = ArrayList<Pair<NoteGroup, MutableList<NoteRow>>>()
        for (r in rows) {
            val last = out.lastOrNull()
            if (last != null && last.first == r.group) last.second.add(r) else out.add(r.group to mutableListOf(r))
        }
        return out
    }

    /** In the list each heading takes one item. Keep the heading above
     *  its first row. A new page may still be waiting for the list. */
    fun revealIndex(groups: List<Pair<NoteGroup, List<NoteRow>>>, id: String): Int? {
        var heading = 0
        for ((_, rows) in groups) {
            val row = rows.indexOfFirst { it.id == id }
            if (row >= 0) return if (row == 0) heading else heading + 1 + row
            heading += 1 + rows.size
        }
        return null
    }

    /** A group's heading; [fixed] gives Pinned, Today, Previous 7 Days
     *  and Previous 30 Days in the app's language. */
    fun heading(g: NoteGroup, fixed: (NoteGroup) -> String, locale: Locale = Locale.getDefault()): String = when (g) {
        is NoteGroup.Month -> Month.of(g.month.toInt().coerceIn(1, 12)).getDisplayName(TextStyle.FULL_STANDALONE, locale)
        is NoteGroup.Year -> g.year.toString()
        else -> fixed(g)
    }

    /** A row's time as its stamp says, in the zone [offsetMinutes] east of
     *  UTC: "9:50 PM", "Sunday", "11/12/26". */
    fun stamp(row: NoteRow, offsetMinutes: Int, h24: Boolean, locale: Locale = Locale.getDefault()): String {
        val at = Instant.ofEpochMilli(row.updatedMs).atOffset(ZoneOffset.ofTotalSeconds(offsetMinutes * 60))
        return when (row.stamp) {
            NoteStamp.TIME -> at.format(if (h24) DateTimeFormatter.ofPattern("HH:mm", locale) else DateTimeFormatter.ofPattern("h:mm a", locale))
            NoteStamp.WEEKDAY -> at.dayOfWeek.getDisplayName(TextStyle.FULL, locale)
            NoteStamp.DATE -> at.format(DateTimeFormatter.ofLocalizedDate(FormatStyle.SHORT).withLocale(locale))
        }
    }
}
