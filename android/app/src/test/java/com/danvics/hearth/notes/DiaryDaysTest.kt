package com.danvics.hearth.notes

import com.danvics.hearth.core.NoteDay
import com.danvics.hearth.core.NoteMonth
import org.junit.Assert.assertEquals
import org.junit.Test
import java.time.DayOfWeek
import java.time.Instant
import java.time.LocalDate
import java.time.YearMonth
import java.time.ZoneId
import java.util.Locale

/** A diary's days as the phone writes and lays them out. */
class DiaryDaysTest {
    @Test
    fun todayIsTheAccountsDay() {
        val tokyo = ZoneId.of("Asia/Tokyo")
        val at = Instant.parse("2026-12-24T23:30:00Z").toEpochMilli()
        assertEquals(LocalDate.of(2026, 12, 25), DiaryDays.today(DiaryDays.zone("Africa/Lagos", tokyo), at))
        assertEquals(LocalDate.of(2026, 12, 24), DiaryDays.today(DiaryDays.zone("America/New_York", tokyo), at))
        // None, and one the phone does not know: the phone's.
        assertEquals(tokyo, DiaryDays.zone("", tokyo))
        assertEquals(tokyo, DiaryDays.zone("Mars/Olympus", tokyo))
        assertEquals(30 * 60_000L, DiaryDays.msToTomorrow(ZoneId.of("UTC"), at))
    }

    @Test
    fun aDayIsWrittenInThePhonesLanguage() {
        val day = NoteDay("2026-12-24", "")
        assertEquals("Thursday, December 24, 2026", DiaryDays.label(day, Locale.US))
        assertEquals("jeudi 24 décembre 2026", DiaryDays.label(day, Locale.FRANCE))
        assertEquals("Thursday, December 24, 2026 · Trip", DiaryDays.label(day.copy(words = "Trip"), Locale.US))
        // A subpage, or a date written out long ago: its own title.
        assertEquals(null, DiaryDays.label(NoteDay("2026-12-24", null), Locale.US))
        assertEquals(null, DiaryDays.label(null, Locale.US))
        assertEquals("December 2026", DiaryDays.monthName(YearMonth.of(2026, 12), Locale.US))
    }

    @Test
    fun aMonthsWeeksBeginOnTheRegionsFirstDay() {
        assertEquals(DayOfWeek.SUNDAY, DiaryDays.weekdays(Locale.US).first())
        assertEquals(DayOfWeek.MONDAY, DiaryDays.weekdays(Locale.UK).first())
        // December 2026 begins on a Tuesday.
        val sunday = DiaryDays.weeks(YearMonth.of(2026, 12), DayOfWeek.SUNDAY)
        assertEquals(listOf(null, null, 1, 2, 3, 4, 5), sunday.first().map { it?.dayOfMonth })
        assertEquals(listOf(27, 28, 29, 30, 31, null, null), sunday.last().map { it?.dayOfMonth })
        assertEquals(listOf(null, 1, 2, 3, 4, 5, 6), DiaryDays.weeks(YearMonth.of(2026, 12), DayOfWeek.MONDAY).first().map { it?.dayOfMonth })
        // A February that fills four weeks.
        assertEquals(4, DiaryDays.weeks(YearMonth.of(2027, 2), DayOfWeek.MONDAY).size)
    }

    @Test
    fun otherYearsFoldTheirMonths() {
        val months = listOf("2026-12", "2026-11", "2025-03", "2025-01", "2024-07").map { NoteMonth(it, listOf(1u)) }
        val folds = DiaryDays.folds(months, 2026)
        assertEquals(
            listOf("2026-12", "2026-11", "2025: 2", "2024: 1"),
            folds.map { f -> if (f is DiaryDays.Fold.Year) "${f.year}: ${f.months.size}" else (f as DiaryDays.Fold.Month).month.month },
        )
    }
}
