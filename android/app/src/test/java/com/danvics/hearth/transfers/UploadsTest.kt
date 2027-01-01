package com.danvics.hearth.transfers

import java.io.File
import java.io.IOException
import java.io.InputStream
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** What the share sheet and the pickers hand over: all queued, or none. */
class UploadsTest {
    @get:Rule val tmp = TemporaryFolder()

    private val sent = mutableListOf<String>()

    private fun queue(sources: List<String>, wanted: () -> Boolean = { true }, open: (String) -> InputStream?): List<Long> =
        Uploads.queueAll(sources, sources, { File(tmp.root, it) }, wanted, open) { file, name ->
            sent += "$name=${file.readText()}"
            sent.size.toLong()
        }

    private fun left() = tmp.root.list().orEmpty().toList()

    /** A stream another app fetches from the web, its connection lost after some bytes. */
    private fun cut() = object : InputStream() {
        private var n = 0
        override fun read(): Int = if (n++ < 10) 'x'.code else throw IOException("connection reset")
    }

    @Test
    fun everyFileIsQueuedUnderItsName() {
        assertEquals(listOf(1L, 2L), queue(listOf("a", "b")) { "of $it".byteInputStream() })
        assertEquals(listOf("a=of a", "b=of b"), sent)
    }

    /** The first file was once queued before the second failed, and again by the next Save. */
    @Test
    fun aFileWhoseConnectionIsLostLeavesNothingBehind() {
        val failures = listOf<(String) -> InputStream?>(
            { cut() },
            { null },
            { throw SecurityException("no grant") },
        )
        for (failure in failures) {
            val e = runCatching { queue(listOf("a", "b")) { if (it == "b") failure(it) else it.byteInputStream() } }.exceptionOrNull()
            assertEquals("b could not be read", (e as IOException).message)
            assertTrue(sent.isEmpty())
            assertEquals(emptyList<String>(), left())
        }
        queue(listOf("a", "b")) { it.byteInputStream() }
        assertEquals(listOf("a=a", "b=b"), sent)
    }

    /** The device's store failed at the second of three: the first is on its way, the others leave nothing in staging. */
    @Test
    fun aFailureWhileQueuingLeavesOnlyTheQueuedFile() {
        val names = listOf("a", "b", "c")
        val e = runCatching {
            Uploads.queueAll(names, names, { File(tmp.root, it) }, { true }, { it.byteInputStream() }) { _, name ->
                check(name != "b") { "store" }
                sent += name
                1L
            }
        }.exceptionOrNull()
        assertEquals("store", e?.message)
        assertEquals(listOf("a"), sent)
        assertEquals(listOf("a"), left())
    }

    /** The sheet cancelled while a slow file is read: it was uploaded all the same. */
    @Test
    fun aShareCancelledWhileItIsReadIsNotUploaded() {
        var open = true
        assertEquals(emptyList<Long>(), queue(listOf("a", "b"), { open }) { open = false; it.byteInputStream() })
        assertTrue(sent.isEmpty())
        assertEquals(emptyList<String>(), left())
    }
}
