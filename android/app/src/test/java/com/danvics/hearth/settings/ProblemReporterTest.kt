package com.danvics.hearth.settings

import com.danvics.hearth.MainRule
import com.danvics.hearth.StandIn
import com.danvics.hearth.testCore
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** Report a problem through the model, against the stand-in. */
class ProblemReporterTest {
    @get:Rule val main = MainRule()
    @get:Rule val tmp = TemporaryFolder()

    @Test
    fun aReportReachesHearth() = runBlocking {
        StandIn().use { s ->
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            val m = ProblemReporter(core)
            m.send("Pixel", "Hearth 1.6.0 (17)\ntransfers run: core Internal: x")
            assertEquals(ReportState.Sent, withTimeout(10_000) { m.report.first { it != ReportState.Sending } })
        }
    }

    @Test
    fun withNoNetworkTheShareSheetIsOffered() = runBlocking {
        StandIn().use { s ->
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            s.network(false)
            val m = ProblemReporter(core)
            m.send("Pixel", "Hearth 1.6.0 (17)")
            assertEquals(ReportState.Offline, withTimeout(15_000) { m.report.first { it != ReportState.Sending } })
        }
    }

    @Test
    fun theWordsComeFirstThenTheLog() {
        assertEquals("It froze\n\nlog", composeReport("  It froze \n", "log"))
        assertEquals("log", composeReport("   ", "log"))
    }
}
