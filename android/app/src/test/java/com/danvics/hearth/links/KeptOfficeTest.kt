package com.danvics.hearth.links

import android.content.ComponentCallbacks2
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** When Android's memory signals drop the kept Office page. */
class KeptOfficeTest {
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
