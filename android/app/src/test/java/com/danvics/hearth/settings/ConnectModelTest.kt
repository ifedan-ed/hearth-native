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

/** The device grant through the model: the stand-in allows at its second poll. */
class ConnectModelTest {
    @get:Rule val main = MainRule()
    @get:Rule val tmp = TemporaryFolder()

    @Test
    fun opensThePageAndPollsUntilConnected() = runBlocking {
        StandIn().use { s ->
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            val m = ConnectModel(core)
            assertEquals(ConnectState.Idle, m.connect.value)
            val opened = mutableListOf<String>()
            m.start("Pixel") { opened += it; true }
            val done = withTimeout(15_000) { m.connect.first { it is ConnectState.Connected } }
            assertEquals(ConnectState.Connected("d_1"), done)
            assertEquals(listOf("http://standin/connect/g_standin"), opened)
            assertEquals("d_1", core.syncDevice())
        }
    }

    @Test
    fun noBrowserStopsThere() = runBlocking {
        StandIn().use { s ->
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            val m = ConnectModel(core)
            m.start("Pixel") { false }
            assertEquals(ConnectState.NoBrowser, withTimeout(10_000) { m.connect.first { it != ConnectState.Idle } })
        }
    }
}
