package com.danvics.hearth.notes

import com.danvics.hearth.core.NoteDay
import com.danvics.hearth.core.NoteMonth
import com.danvics.hearth.core.NoteRow
import java.time.DateTimeException
import java.time.DayOfWeek
import java.time.Instant
import java.time.LocalDate
import java.time.YearMonth
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.time.format.TextStyle
import java.time.temporal.WeekFields
import java.util.Locale

/**
 * A diary's days as the phone writes and lays them out: which day is
 * today, a date in the phone's language, a month's weeks, and the months
 * folded into years. The core says which day a page is ([NoteDay]).
 */
object DiaryDays {
    /** The zone that says which day it is: the account's ([name],
     *  `Africa/Lagos`), or [device]'s when the account has none or one
     *  this phone does not know. */
    fun zone(name: String, device: ZoneId = ZoneId.systemDefault()): ZoneId = try {
        if (name.isEmpty()) device else ZoneId.of(name)
    } catch (e: DateTimeException) {
        device
    }

    /** Today in [zone]. */
    fun today(zone: ZoneId, nowMs: Long): LocalDate = Instant.ofEpochMilli(nowMs).atZone(zone).toLocalDate()

    /** How long until the next day begins in [zone]. */
    fun msToTomorrow(zone: ZoneId, nowMs: Long): Long =
        today(zone, nowMs).plusDays(1).atStartOfDay(zone).toInstant().toEpochMilli() - nowMs

    /** "Thursday, December 24, 2026", as the phone's language writes it. */
    fun written(day: LocalDate, locale: Locale = Locale.getDefault()): String =
        day.format(DateTimeFormatter.ofLocalizedDate(FormatStyle.FULL).withLocale(locale))

    /** A day's page by its written date and the words after it, or null
     *  when its title is shown as it is. */
    fun label(day: NoteDay?, locale: Locale = Locale.getDefault()): String? {
        val words = day?.words ?: return null
        val date = written(LocalDate.parse(day.date), locale)
        return if (words.isEmpty()) date else "$date · $words"
    }

    /** What [row] is called wherever it is listed: a diary's day by its
     *  written date, any other note by its title. */
    fun title(row: NoteRow, locale: Locale = Locale.getDefault()): String = label(row.day, locale) ?: row.title

    /** "December 2026". */
    fun monthName(month: YearMonth, locale: Locale = Locale.getDefault()): String =
        "${month.month.getDisplayName(TextStyle.FULL_STANDALONE, locale)} ${month.year}"

    /** The days of the week in the order the phone's region keeps. */
    fun weekdays(locale: Locale = Locale.getDefault()): List<DayOfWeek> {
        val first = WeekFields.of(locale).firstDayOfWeek
        return (0L..6L).map(first::plus)
    }

    /** [month]'s weeks from [first]: seven places each, null outside it. */
    fun weeks(month: YearMonth, first: DayOfWeek): List<List<LocalDate?>> {
        val lead = (month.atDay(1).dayOfWeek.value - first.value + 7) % 7
        val days = List<LocalDate?>(lead) { null } + (1..month.lengthOfMonth()).map(month::atDay)
        return days.chunked(7).map { w -> w + List(7 - w.size) { null } }
    }

    /** The months as the list folds them: this [year]'s each on its own,
     *  then every other year with its months. Newest first, as given. */
    fun folds(months: List<NoteMonth>, year: Int): List<Fold> {
        val (now, others) = months.partition { YearMonth.parse(it.month).year == year }
        return now.map { Fold.Month(it) } +
            others.groupBy { YearMonth.parse(it.month).year }.map { (y, of) -> Fold.Year(y, of) }
    }

    /** One fold of the list. */
    sealed interface Fold {
        /** A month and its days. */
        data class Month(val month: NoteMonth) : Fold

        /** Another year and its months. */
        data class Year(val year: Int, val months: List<NoteMonth>) : Fold
    }
}
