package com.danvics.hearth.transfers

import com.danvics.hearth.core.TransferInfo
import com.danvics.hearth.core.TransferKind
import com.danvics.hearth.core.TransferState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * A transfers run is a foreground service (before Android 14) or the
 * person's job (after it) only when something is queued: a run with nothing
 * to do ended as soon as it began, and its service was stopped while
 * Android waited for the next run's start of it, which crashed the app (the
 * live walk, 2026-12-09).
 */
class TransferWorkerTest {
    private fun t(state: TransferState, kind: TransferKind = TransferKind.UPLOAD, size: Long = 10, done: Long = 0) =
        TransferInfo(1, kind, "/Walk/a.txt", "a.txt", size, done, state, "", "")

    @Test
    fun aQueuedTransferIsWorthShowing() {
        assertTrue(TransferRounds.anyQueued(listOf(t(TransferState.DONE), t(TransferState.QUEUED))))
    }

    @Test
    fun nothingQueuedStaysAJob() {
        assertFalse(TransferRounds.anyQueued(emptyList()))
        assertFalse(TransferRounds.anyQueued(listOf(t(TransferState.DONE), t(TransferState.FAILED), t(TransferState.CONFLICT), t(TransferState.CANCELLED))))
    }

    /** What Android is told of the job's size: what is left, each way. */
    @Test
    fun theJobsBytesAreThoseLeft() {
        val all = listOf(
            t(TransferState.QUEUED, size = 100, done = 30),
            t(TransferState.QUEUED, size = 5),
            t(TransferState.QUEUED, TransferKind.DOWNLOAD, size = 0),
            t(TransferState.QUEUED, TransferKind.DOWNLOAD, size = 50, done = 10),
            t(TransferState.DONE, size = 1000),
        )
        assertEquals(TransferJobService.Bytes(down = 40, up = 75), TransferJobService.bytes(all))
        assertEquals(TransferJobService.Bytes(0, 0), TransferJobService.bytes(emptyList()))
    }
}
