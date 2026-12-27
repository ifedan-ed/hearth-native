package com.danvics.hearth.transfers

import com.danvics.hearth.core.TransferInfo
import com.danvics.hearth.core.TransferKind
import com.danvics.hearth.core.TransferState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** What the transfers' notification says (TransferNotice.of). */
class TransferNoticeTest {
    private fun t(id: Long, state: TransferState, size: Long = 100, done: Long = 0, kind: TransferKind = TransferKind.UPLOAD) =
        TransferInfo(id, kind, "/Walk/$id.txt", "$id.txt", size, done, state, "", "")

    @Test
    fun oneFileByItsNameWithTheNewestBytes() {
        val n = TransferNotice.of(listOf(t(1, TransferState.QUEUED, done = 10)), mutableSetOf(), mapOf(1L to 42L))
        assertEquals(TransferNotice("1.txt", 1, true, 42), n)
    }

    @Test
    fun severalByTheirNumberAndTheDoneOnesStillCount() {
        val seen = mutableSetOf<Long>()
        assertEquals(0, TransferNotice.of(listOf(t(1, TransferState.QUEUED), t(2, TransferState.QUEUED)), seen, emptyMap())!!.percent)
        val later = TransferNotice.of(listOf(t(1, TransferState.DONE), t(2, TransferState.QUEUED)), seen, mapOf(2L to 50L))
        assertEquals(TransferNotice("", 2, true, 75), later)
    }

    @Test
    fun whatWasDoneBeforeTheRunAndWhatWasCancelledIsLeftOut() {
        val seen = mutableSetOf(3L)
        val all = listOf(t(1, TransferState.DONE), t(2, TransferState.QUEUED), t(3, TransferState.CANCELLED))
        assertEquals(TransferNotice("2.txt", 1, true, 0), TransferNotice.of(all, seen, emptyMap()))
    }

    @Test
    fun aSizeNotKnownHasNoPercentAndBothWaysNoWord() {
        assertNull(TransferNotice.of(listOf(t(1, TransferState.QUEUED, size = 0)), mutableSetOf(), emptyMap())!!.percent)
        val both = listOf(t(1, TransferState.QUEUED), t(2, TransferState.QUEUED, kind = TransferKind.DOWNLOAD))
        assertNull(TransferNotice.of(both, mutableSetOf(), emptyMap())!!.up)
    }

    @Test
    fun nothingLeftSaysNothing() {
        assertNull(TransferNotice.of(listOf(t(1, TransferState.DONE)), mutableSetOf(1L), emptyMap()))
    }
}
