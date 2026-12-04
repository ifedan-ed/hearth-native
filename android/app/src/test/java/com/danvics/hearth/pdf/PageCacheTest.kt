package com.danvics.hearth.pdf

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** The page pictures' cache: bytes counted, least recently used out
 *  first, and a trim (Android asking for memory back) leaves only the
 *  page in view. */
class PageCacheTest {
    private fun cache(capacity: Long) = PageCache<String, ByteArray>(capacity) { it.size.toLong() }

    @Test
    fun aTrimEmptiesAllButThePageInView() {
        val c = cache(100)
        for (p in 0..5) c.put(pageKey(1, p, 800), ByteArray(10))
        trimPictures(c, 3)
        assertEquals(listOf(pageKey(1, 3, 800)), c.keys)
        assertEquals(10L, c.held)
    }

    @Test
    fun theLeastRecentlyUsedGoFirst() {
        val c = cache(30)
        c.put("a", ByteArray(10))
        c.put("b", ByteArray(10))
        c.put("c", ByteArray(10))
        c["a"]
        c.put("d", ByteArray(10))
        assertEquals(listOf("c", "a", "d"), c.keys)
        assertEquals(30L, c.held)
    }

    @Test
    fun shrinkingAndOversizeValues() {
        val c = cache(30)
        c.put("a", ByteArray(10))
        c.put("b", ByteArray(10))
        c.capacity = 15
        assertEquals(listOf("b"), c.keys)
        c.put("big", ByteArray(16))
        assertNull(c["big"])
        assertEquals(10L, c.held)
    }
}
