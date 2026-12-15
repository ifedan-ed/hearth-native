package com.danvics.hearth.notes

import com.danvics.hearth.core.CoreException
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Test

/** An open page's run is started again while the page is open. */
class PageWorkTest {
    @Test
    fun aRunThatEndsWhileThePageIsOpenIsStartedAgain() = runTest {
        var open = true
        var runs = 0
        runWhileOpen(open = { open }) {
            runs++
            // Two runs that end, then a run that goes on until the page is left.
            if (runs <= 2) throw CoreException.Offline()
            open = false
        }
        assertEquals(3, runs)
    }

    @Test
    fun aPageClosedBetweenRunsGetsOneLastRun() = runTest {
        var open = true
        var runs = 0
        runWhileOpen(open = { open }) {
            runs++
            if (runs == 1) throw CoreException.Offline()
            // Closed while waiting to start again: this run sends what is left.
            if (runs == 2) open = false
        }
        assertEquals(2, runs)
    }
}
