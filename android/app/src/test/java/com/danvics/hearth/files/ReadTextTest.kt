package com.danvics.hearth.files

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/** What the text viewer reads of a file, and when it may be edited: only
 *  a file read whole and as it is, so that saving loses nothing. */
class ReadTextTest {
    private fun read(bytes: ByteArray, limit: Int = 100): ReadText {
        val f = File.createTempFile("text", ".md")
        try {
            f.writeBytes(bytes)
            return readText(f, limit)
        } finally {
            f.delete()
        }
    }

    @Test
    fun aWholeFile() {
        val r = read("# Café\r\n".toByteArray())
        assertEquals("# Café\r\n", r.text)
        assertTrue(r.whole)
        assertTrue("an empty file", read(ByteArray(0)).whole)
        assertTrue("just the limit", read(ByteArray(100) { 'a'.code.toByte() }).whole)
    }

    @Test
    fun aPartOfALongFile() {
        val r = read(ByteArray(101) { 'a'.code.toByte() })
        assertEquals(100, r.text.length)
        assertFalse(r.whole)
    }

    @Test
    fun anotherEncoding() = assertFalse(read(byteArrayOf(0x63, 0x61, 0x66, 0xE9.toByte())).whole)
}
