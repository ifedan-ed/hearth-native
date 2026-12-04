package com.danvics.hearth.talk

import com.danvics.hearth.talk.model.Day
import com.danvics.hearth.talk.model.When
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZoneOffset
import org.junit.Assert.assertEquals
import org.junit.Test

/** The list's times and the chat's day lines (Thursday 3 December 2026, 09:41). */
class TimesTest {
    private fun at(y: Int, m: Int, d: Int, h: Int = 12) = LocalDate.of(y, m, d).atTime(LocalTime.of(h, 0)).toInstant(ZoneOffset.UTC).toEpochMilli()
    private val t = Samples.times

    @Test fun today_is_the_time() = assertEquals(When.Time(LocalTime.of(8, 0)), t.row(at(2026, 12, 3, 8)))
    @Test fun yesterday_is_yesterday() = assertEquals(When.Yesterday, t.row(at(2026, 12, 2)))
    @Test fun earlier_this_week_is_the_day() = assertEquals(When.Weekday(DayOfWeek.MONDAY), t.row(at(2026, 11, 30)))
    @Test fun last_week_is_the_date() = assertEquals(When.Date(LocalDate.of(2026, 11, 28), false), t.row(at(2026, 11, 28)))
    @Test fun last_year_has_the_year() = assertEquals(When.Date(LocalDate.of(2025, 12, 31), true), t.row(at(2025, 12, 31)))

    @Test fun day_lines() {
        assertEquals(Day.Today, t.day(LocalDate.of(2026, 12, 3)))
        assertEquals(Day.Yesterday, t.day(LocalDate.of(2026, 12, 2)))
        assertEquals(Day.Weekday(DayOfWeek.TUESDAY), t.day(LocalDate.of(2026, 12, 1)))
        assertEquals(Day.Date(LocalDate.of(2026, 11, 20), false), t.day(LocalDate.of(2026, 11, 20)))
    }
}
