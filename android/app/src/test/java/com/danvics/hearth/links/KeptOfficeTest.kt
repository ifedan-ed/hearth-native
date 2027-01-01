package com.danvics.hearth.links

import android.content.ComponentCallbacks2
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.async
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** When Android's memory signals drop the kept Office page. */
class KeptOfficeTest {
    @Test
    fun pullToRefreshAndBackGuardTheSameDocuments() {
        assertTrue(mayHostOffice("/office/7"))
        assertTrue(mayHostOffice("/s/share?path=%2Fa.docx"))
        assertFalse(isOfficePath("/s/share"))
        assertFalse(mayHostOffice("/files/recent"))
        assertFalse(mayHostOffice("/spaces"))
    }

    @Suppress("DEPRECATION")
    @Test
    fun anEditorSurvivesMemoryWarningsFromOpenUntilClose() = runTest {
        var dropped = 0
        val memory = KeptOfficeMemory { dropped++ }
        val reply = CompletableDeferred<Boolean>()
        val opening = async(start = CoroutineStart.UNDISPATCHED) { memory.open { reply.await() } }
        memory.onTrimMemory(ComponentCallbacks2.TRIM_MEMORY_RUNNING_CRITICAL)
        memory.onLowMemory()
        assertEquals(0, dropped)

        reply.complete(true)
        assertTrue(opening.await())
        memory.onTrimMemory(ComponentCallbacks2.TRIM_MEMORY_RUNNING_LOW)
        // A second open refused by the page cannot release the first one.
        assertFalse(memory.open { false })
        memory.onTrimMemory(ComponentCallbacks2.TRIM_MEMORY_BACKGROUND)
        memory.onTrimMemory(ComponentCallbacks2.TRIM_MEMORY_COMPLETE)
        memory.onLowMemory()
        assertEquals(0, dropped)
        memory.close()
        memory.onTrimMemory(ComponentCallbacks2.TRIM_MEMORY_BACKGROUND)
        assertEquals(1, dropped)
    }

    @Suppress("DEPRECATION")
    @Test
    fun cancelledAndRefusedOpensLeaveTheCacheReclaimable() = runTest {
        var dropped = 0
        val memory = KeptOfficeMemory { dropped++ }
        val reply = CompletableDeferred<Boolean>()
        val opening = async(start = CoroutineStart.UNDISPATCHED) { memory.open { reply.await() } }
        assertFalse(memory.open { false })
        memory.onLowMemory()
        assertEquals(0, dropped)
        opening.cancelAndJoin()
        memory.onTrimMemory(ComponentCallbacks2.TRIM_MEMORY_UI_HIDDEN)
        assertEquals(0, dropped)
        memory.onLowMemory()
        assertEquals(1, dropped)
    }

    @Suppress("DEPRECATION")
    @Test
    fun goesWhenMemoryRunsLowOrInTheBackground() {
        assertFalse(KeptOffice.dropsAt(ComponentCallbacks2.TRIM_MEMORY_RUNNING_MODERATE))
        assertFalse(KeptOffice.dropsAt(ComponentCallbacks2.TRIM_MEMORY_UI_HIDDEN))
        assertTrue(KeptOffice.dropsAt(ComponentCallbacks2.TRIM_MEMORY_RUNNING_LOW))
        assertTrue(KeptOffice.dropsAt(ComponentCallbacks2.TRIM_MEMORY_RUNNING_CRITICAL))
        assertTrue(KeptOffice.dropsAt(ComponentCallbacks2.TRIM_MEMORY_BACKGROUND))
        assertTrue(KeptOffice.dropsAt(ComponentCallbacks2.TRIM_MEMORY_COMPLETE))
    }
}
