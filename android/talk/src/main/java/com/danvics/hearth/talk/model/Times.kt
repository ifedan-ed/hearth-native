package com.danvics.hearth.talk.model

import java.time.DayOfWeek
import java.time.Instant
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZoneId
import java.time.temporal.TemporalAdjusters

/**
 * When something happened, as Talk says it: the decision only, so it is
 * tested on the JVM; the screens turn it into words (strings.xml) and
 * the locale's formats.
 *
 * - today: the time ("09:38");
 * - yesterday: "Yesterday";
 * - earlier this week (since Monday): the day's name ("Tuesday");
 * - earlier this year: the date ("28/11");
 * - before: the date with the year.
 */
sealed interface When {
    data class Time(val time: LocalTime) : When
    data object Yesterday : When
    data class Weekday(val day: DayOfWeek) : When
    data class Date(val date: LocalDate, val withYear: Boolean) : When
}

/** A day separator in a chat: Today, Yesterday, a day of this week, or a date. */
sealed interface Day {
    data object Today : Day
    data object Yesterday : Day
    data class Weekday(val day: DayOfWeek) : Day
    data class Date(val date: LocalDate, val withYear: Boolean) : Day
}

/** Reads times against [now] in [zone]. */
class Times(private val zone: ZoneId, private val now: () -> Long) {
    fun dateOf(ms: Long): LocalDate = Instant.ofEpochMilli(ms).atZone(zone).toLocalDate()

    /** A list row's time. */
    fun row(ms: Long): When {
        val day = dateOf(ms)
        val today = dateOf(now())
        return when {
            day == today -> When.Time(Instant.ofEpochMilli(ms).atZone(zone).toLocalTime())
            day == today.minusDays(1) -> When.Yesterday
            inThisWeek(day, today) -> When.Weekday(day.dayOfWeek)
            else -> When.Date(day, day.year != today.year)
        }
    }

    /** The separator above a day's first message. */
    fun day(date: LocalDate): Day {
        val today = dateOf(now())
        return when {
            date == today -> Day.Today
            date == today.minusDays(1) -> Day.Yesterday
            inThisWeek(date, today) -> Day.Weekday(date.dayOfWeek)
            else -> Day.Date(date, date.year != today.year)
        }
    }

    /** The time inside a bubble. */
    fun clock(ms: Long): LocalTime = Instant.ofEpochMilli(ms).atZone(zone).toLocalTime()

    private fun inThisWeek(day: LocalDate, today: LocalDate): Boolean =
        !day.isAfter(today) && !day.isBefore(today.with(TemporalAdjusters.previousOrSame(DayOfWeek.MONDAY)))
}
