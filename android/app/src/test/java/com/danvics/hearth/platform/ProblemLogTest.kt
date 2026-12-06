package com.danvics.hearth.platform

import com.danvics.hearth.core.CoreException
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The problem log: its lines, how many it keeps, and what it never keeps. */
class ProblemLogTest {
    private class Memory : ProblemStore {
        var text = ""
        override fun read() = text
        override fun write(text: String) { this.text = text }
    }

    @Test
    fun aLineSaysWhenWhereAndWhat() {
        val log = ProblemLog(Memory()) { 0 }
        log.record("transfers", "run", "core Refused 507 quota: No room")
        assertEquals(listOf("1970-01-01T00:00:00Z transfers run: core Refused 507 quota: No room"), log.lines())
    }

    @Test
    fun keepsTheLastThirty() {
        val log = ProblemLog(Memory()) { 0 }
        repeat(35) { log.record("app", "step", "n$it") }
        assertEquals(ProblemLog.KEEP, log.lines().size)
        assertTrue(log.lines().first().endsWith("n5"))
        assertTrue(log.lines().last().endsWith("n34"))
    }

    @Test
    fun aLineStaysOneLineAndShort() {
        val log = ProblemLog(Memory()) { 0 }
        log.record("app", "crash", "first\nsecond " + "x".repeat(500))
        assertEquals(1, log.lines().size)
        assertTrue(log.lines()[0].length < 360)
        assertTrue(log.lines()[0].contains("first second"))
    }

    @Test
    fun pathsAreCutToTheirFirstSegment() {
        assertEquals("open /data/… failed", ProblemLog.scrub("open /data/user/0/com.danvics.hearth/files/Tax.pdf failed"))
        assertFalse(ProblemLog.describe(IllegalStateException("no /storage/emulated/0/Download/Letter.docx")).contains("Letter"))
    }

    @Test
    fun theCoresErrorsAreNamedWithTheirFields() {
        assertEquals("core SignedOut", ProblemLog.describe(CoreException.SignedOut()))
        assertEquals("core Refused 409 conflict: Already there", ProblemLog.describe(CoreException.Refused(409.toUShort(), "conflict", "Already there")))
    }

    @Test
    fun theReportLeadsWithTheAppAndDevice() {
        val log = ProblemLog(Memory()) { 0 }
        log.record("files", "refresh", "core Internal: x")
        assertEquals("Hearth 1.6.0 (17), Android 15\n1970-01-01T00:00:00Z files refresh: core Internal: x", log.report("Hearth 1.6.0 (17), Android 15"))
    }
}
