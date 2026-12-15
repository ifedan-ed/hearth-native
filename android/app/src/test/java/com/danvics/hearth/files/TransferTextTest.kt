package com.danvics.hearth.files

import org.junit.Assert.assertEquals
import org.junit.Test
import java.util.Locale

class TransferTextTest {
    @Test
    fun bytesOfAllAndTheSpeedApart() {
        val l = Locale.UK
        assertEquals("Uploading · 12 MB / 80 MB", TransferText.line("Uploading", 12L shl 20, 80L shl 20, l))
        assertEquals("Waiting · 0 B / 80 MB", TransferText.line("Waiting", 0, 80L shl 20, l))
        assertEquals("Done", TransferText.line("Done", 0, 0, l))
        assertEquals("2.0 MB/s", TransferText.speed(2L shl 20, l))
        assertEquals(null, TransferText.speed(0, l))
    }
}
