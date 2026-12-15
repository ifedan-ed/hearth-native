package com.danvics.hearth.transfers

import com.danvics.hearth.core.TransferInfo
import com.danvics.hearth.core.TransferKind
import com.danvics.hearth.core.TransferState
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * A transfers run is a foreground service only when something is queued:
 * a run with nothing to do ended as soon as it began, and its service was
 * stopped while Android waited for the next run's start of it, which
 * crashed the app (the live walk, 2026-12-09).
 */
class TransferWorkerTest {
    private fun t(state: TransferState) =
        TransferInfo(1, TransferKind.UPLOAD, "/Walk/a.txt", "a.txt", 10, 0, state, "", "")

    @Test
    fun aQueuedTransferAsksForTheForeground() {
        assertTrue(TransferWorker.needsForeground(listOf(t(TransferState.DONE), t(TransferState.QUEUED))))
    }

    @Test
    fun nothingQueuedStaysAJob() {
        assertFalse(TransferWorker.needsForeground(emptyList()))
        assertFalse(TransferWorker.needsForeground(listOf(t(TransferState.DONE), t(TransferState.FAILED), t(TransferState.CONFLICT), t(TransferState.CANCELLED))))
    }
}
