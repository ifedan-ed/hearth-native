package com.danvics.hearth.files

import org.junit.Assert.assertEquals
import org.junit.Test
import java.time.ZoneOffset
import java.util.Locale

class EntryTextTest {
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
        assertEquals("28 Nov 2026", EntryText.date(1_795_824_000_000, Locale.UK, ZoneOffset.UTC))
    }
}
