package com.danvics.hearth.pdf

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Drawing ahead against the page cache: at phone and large tablet page
 * sizes, the page in view is never pushed out by the pages drawn ahead
 * of it and the one behind (the cache's least-recently-used order,
 * modelled here as PageBitmaps' LruCache keeps it: by bytes).
 */
class PagesAheadTest {
    private val mb = 1024L * 1024

    /** A byte-counted least-recently-used cache, as PageBitmaps' is. */
    private class Lru(val capacity: Long) {
        val pages = LinkedHashMap<Int, Long>(16, 0.75f, true)
        fun put(page: Int, bytes: Long) {
            pages[page] = bytes
            while (pages.values.sum() > capacity) pages.remove(pages.keys.first())
        }
        fun get(page: Int) = pages[page]
    }

    /** Reading onward from page 0 to [last]: each page shown, then the
     *  ones ahead and the one behind drawn as PdfPages does; the page in
     *  view must still be cached after every drawing ahead. */
    private fun readThrough(pageBytes: Long, capacity: Long, last: Int = 30) {
        val cache = Lru(capacity)
        val ahead = pagesAhead(pageBytes, capacity, 4)
        for (near in 0..last) {
            if (cache.get(near) == null) cache.put(near, pageBytes)
            for (p in (1..ahead).map { near + it } + (near - 1)) {
                if (p < 0) continue
                if (cache.get(p) == null) cache.put(p, pageBytes)
                assertTrue("page $near pushed out drawing $p (ahead $ahead)", cache.pages.containsKey(near))
            }
        }
    }

    @Test
    fun tabletLargePagesKeepThePageInView() {
        // A tablet at 1600 px wide, a letter page: about 12.6 MiB a
        // picture; a 512 MiB heap's eighth (64 MiB) holds five, so three
        // ahead, not four; at 2000 px (about 19.7 MiB) it holds three, so
        // one ahead.
        val page = 1600L * 2070 * 4
        val capacity = 512 * mb / 8
        assertEquals(3, pagesAhead(page, capacity, 4))
        readThrough(page, capacity)
        val wide = 2000L * 2588 * 4
        assertEquals(1, pagesAhead(wide, capacity, 4))
        readThrough(wide, capacity)
    }

    @Test
    fun phonePagesDrawTheMostAhead() {
        val page = 1080L * 1400 * 4
        val capacity = 512 * mb / 8
        assertEquals(4, pagesAhead(page, capacity, 4))
        readThrough(page, capacity)
    }

    @Test
    fun aSmallCacheStillDrawsOneAhead() {
        assertEquals(1, pagesAhead(13 * mb, 20 * mb, 4))
        assertEquals(4, pagesAhead(0, 20 * mb, 4))
    }
}
