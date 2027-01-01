package com.danvics.hearth.files

import org.junit.Assert.assertEquals
import org.junit.Test
import java.time.ZoneOffset
import java.util.Locale

class EntryTextTest {
    @Test
    fun renameSelectsOnlyThePartBeforeAFileExtension() {
        fun selected(name: String, dir: Boolean = false) = name.take(EntryText.renameEnd(name, dir))
        assertEquals("Contract", selected("Contract.pdf"))
        assertEquals("one.two", selected("one.two.txt"))
        assertEquals("Résumé 📄", selected("Résumé 📄.pdf"))
        assertEquals("Plans.v2", selected("Plans.v2", dir = true))
        for (name in listOf(".env", ".env.local", "README", "end.", "")) assertEquals(name, selected(name))
    }

    @Test
    fun sizesReadAsOnTheWeb() {
        val l = Locale.UK
        assertEquals("0 B", EntryText.size(0, l))
        assertEquals("1023 B", EntryText.size(1023, l))
        assertEquals("1.0 KB", EntryText.size(1024, l))
        assertEquals("47 KB", EntryText.size(48_213, l))
        assertEquals("1.1 MB", EntryText.size(1_204_311, l))
        assertEquals("174 MB", EntryText.size(182_000_000, l))
        assertEquals("1,0 KB", EntryText.size(1024, Locale.GERMANY))
    }

    @Test
    fun datesAreTheLocalesMediumForm() {
        // 28 Nov 2026, seen from the next year: the year shown.
        val nextYear = java.time.Instant.parse("2027-01-05T10:00:00Z")
        assertEquals("28 Nov 2026", EntryText.date(1_795_824_000_000, Locale.UK, ZoneOffset.UTC, nextYear))
        assertEquals("Nov 28, 2026", EntryText.date(1_795_824_000_000, Locale.US, ZoneOffset.UTC, nextYear))
    }

    @Test
    fun thisYearsDatesLeaveTheYearOut() {
        val sameYear = java.time.Instant.parse("2026-12-03T10:00:00Z")
        assertEquals("28 Nov", EntryText.date(1_795_824_000_000, Locale.UK, ZoneOffset.UTC, sameYear))
        assertEquals("Nov 28", EntryText.date(1_795_824_000_000, Locale.US, ZoneOffset.UTC, sameYear))
    }

    @Test
    fun theYearAndItsSeparatorsComeOut() {
        assertEquals("MMM d", EntryText.withoutYear("MMM d, y"))
        assertEquals("d MMM", EntryText.withoutYear("d MMM y"))
        assertEquals("MM/dd", EntryText.withoutYear("y/MM/dd"))
        assertEquals("dd.MM", EntryText.withoutYear("dd.MM.y"))
    }
}
