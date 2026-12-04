package com.danvics.hearth.reader

import org.junit.Assert.assertEquals
import org.junit.Test

/** The reader's text size: the system's until the person picks one. */
class ReaderLookTest {
    @Test
    fun theSystemsSizeUntilThePersonPicksOne() {
        // Large text on the device: the book follows it.
        val look = ReaderLook(ReaderLook.AUTO, systemScale = 1.3)
        // (look.size is what preferences() hands Readium as its font size;
        // Readium's preferences cannot be made on the JVM, where its Theme
        // needs android.graphics.Color, so the size is checked here and
        // the drawn text in the emulator's large-text pictures.)
        assertEquals(1.3, look.size, 1e-9)

        // One step bigger: the person's own size from there on, whatever
        // the system's later.
        val bigger = look.bigger()
        assertEquals(1.425, bigger.ownSize!!, 1e-9)
        assertEquals(1.425, bigger.copy(systemScale = 0.85).size, 1e-9)

        // A system size outside the reader's range is held to it.
        assertEquals(ReaderLook.MAX, ReaderLook(ReaderLook.AUTO, systemScale = 4.0).size, 1e-9)
    }
}
