package com.danvics.hearth.tasks

import com.danvics.hearth.core.QuickReading
import com.danvics.hearth.core.TaskDue
import java.time.DayOfWeek
import java.time.Instant
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZoneId
import java.time.ZonedDateTime
import java.time.format.DateTimeFormatter
import java.time.format.TextStyle
import java.time.temporal.TemporalAdjusters
import java.util.Locale

/**
 * Tasks' words for days and times, in the person's language and clock
 * (the core gives days as offsets from today, so the app names them),
 * and the dues the task sheet writes back as Hearth keeps them: a day
 * `YYYY-MM-DD`, or a moment in UTC.
 */
object TaskText {
    /** A day [offset] days from [today]: Today, Tomorrow, Yesterday (the
     *  words given), the weekday within the coming week, else the date. */
    fun day(offset: Int, today: LocalDate, words: Words, locale: Locale = Locale.getDefault()): String = when (offset) {
        0 -> words.today
        1 -> words.tomorrow
        -1 -> words.yesterday
        in 2..6 -> today.plusDays(offset.toLong()).dayOfWeek.getDisplayName(TextStyle.FULL, locale)
        else -> {
            val d = today.plusDays(offset.toLong())
            val pattern = if (d.year == today.year) "d MMM" else "d MMM yyyy"
            d.format(DateTimeFormatter.ofPattern(pattern, locale))
        }
    }

    /** A due as a row shows it: its day, and its time when it has one. */
    fun due(d: TaskDue, today: LocalDate, words: Words, zone: ZoneId = ZoneId.systemDefault(), h24: Boolean = true, locale: Locale = Locale.getDefault()): String {
        val day = day(d.dayOffset, today, words, locale)
        if (d.allDay) return day
        return "$day ${time(d.atMs, zone, h24, locale)}"
    }

    /** A due under the heading of the day [head] (null: no such heading):
     *  its time alone, or nothing for a whole day, since the heading has
     *  said the day. */
    fun under(head: Int?, d: TaskDue, today: LocalDate, words: Words, zone: ZoneId = ZoneId.systemDefault(), h24: Boolean = true, locale: Locale = Locale.getDefault()): String = when {
        d.dayOffset != head -> due(d, today, words, zone, h24, locale)
        d.allDay -> ""
        else -> time(d.atMs, zone, h24, locale)
    }

    /** The day a put-off task goes to, days from today: tomorrow, or the
     *  day after its own when that is later. */
    fun postponed(d: TaskDue?): Int = maxOf(d?.dayOffset ?: 0, 0) + 1

    /** The days the sheet offers at a tap: today, tomorrow, and the coming
     *  Saturday, or the Monday after when Saturday is one of those two. */
    fun quickDays(today: LocalDate): List<QuickDay> {
        val saturday = today.with(TemporalAdjusters.nextOrSame(DayOfWeek.SATURDAY))
        val third = if (saturday > today.plusDays(1)) QuickDay.Name.Weekend to saturday
        else QuickDay.Name.NextWeek to today.with(TemporalAdjusters.next(DayOfWeek.MONDAY))
        return listOf(QuickDay(QuickDay.Name.Today, today), QuickDay(QuickDay.Name.Tomorrow, today.plusDays(1)), QuickDay(third.first, third.second))
    }

    /** A day offered by name. */
    data class QuickDay(val name: Name, val day: LocalDate) {
        enum class Name { Today, Tomorrow, Weekend, NextWeek }
    }

    /** A moment's time of day on the person's clock. */
    fun time(ms: Long, zone: ZoneId = ZoneId.systemDefault(), h24: Boolean = true, locale: Locale = Locale.getDefault()): String {
        val t = Instant.ofEpochMilli(ms).atZone(zone).toLocalTime()
        return t.format(DateTimeFormatter.ofPattern(if (h24) "HH:mm" else "h:mm a", locale))
    }

    /** A day in the [pattern] the phone writes such dates in (Android's
     *  getBestDateTimePattern), for the header and a day's heading. */
    fun date(day: LocalDate, pattern: String, locale: Locale = Locale.getDefault()): String =
        day.format(DateTimeFormatter.ofPattern(pattern, locale))

    /** Hearth's due for a day, with a time on the person's clock or none. */
    fun dueOf(day: LocalDate, time: LocalTime?, zone: ZoneId = ZoneId.systemDefault()): String =
        if (time == null) day.toString() else ZonedDateTime.of(day, time, zone).toInstant().toString()

    /** A due Hearth wrote, as a day and a time on the person's clock. */
    fun split(due: String, zone: ZoneId = ZoneId.systemDefault()): Pair<LocalDate, LocalTime?>? = when {
        due.isEmpty() -> null
        due.length == 10 -> runCatching { LocalDate.parse(due) to null }.getOrNull()
        else -> runCatching { ZonedDateTime.parse(due).withZoneSameInstant(zone).let { it.toLocalDate() to it.toLocalTime() } }.getOrNull()
    }

    /** RFC 5545's priority as the four levels the flags show (1 high, 2
     *  medium, 3 low, 0 none), as Hearth's web groups them. */
    fun level(priority: Long): Int = when {
        priority in 1..4 -> 1
        priority == 5L -> 2
        priority >= 6 -> 3
        else -> 0
    }

    /** A level's RFC 5545 priority (Todoist's p1 to p4: 1, 5, 9, 0). */
    fun priorityOf(level: Int): Long = when (level) {
        1 -> 1
        2 -> 5
        3 -> 9
        else -> 0
    }

    /** The repeats offered, as the web offers them. */
    val repeats = listOf("", "FREQ=DAILY", "FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR", "FREQ=WEEKLY", "FREQ=MONTHLY", "FREQ=YEARLY")

    /** The spans of [r] that lie inside [text] (the reading may be of an
     *  older line while typing goes on: then none). */
    fun spans(text: String, r: QuickReading?): List<IntRange> {
        if (r == null || r.text != text) return emptyList()
        return r.spans.mapNotNull { s ->
            val a = s.start.toInt()
            val b = s.end.toInt()
            if (a in 0 until b && b <= text.length) a until b else null
        }
    }

    /** The words for days near today. */
    data class Words(val today: String, val tomorrow: String, val yesterday: String)
}
