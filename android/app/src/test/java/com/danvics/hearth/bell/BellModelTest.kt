package com.danvics.hearth.bell

import com.danvics.hearth.MainRule
import com.danvics.hearth.StandIn
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.ShownNotification
import com.danvics.hearth.platform.BellEvents
import com.danvics.hearth.testCore
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/**
 * The bell through its model and the core, against the stand-in: Hearth's
 * list, what is done here reaching Hearth (read, delete, clear all), what
 * is done on the web arriving live, and a delete made while Hearth cannot
 * be reached kept and sent after.
 */
class BellModelTest {
    @get:Rule val main = MainRule()
    @get:Rule val tmp = TemporaryFolder()

    private suspend fun BellModel.until(what: (BellState) -> Boolean) = withTimeout(10_000) { bell.first(what) }
    private fun BellModel.ids() = bell.value.items.map { it.id }

    @Test
    fun theListFollowsHearthAndChangesReachIt() = runBlocking {
        StandIn().use { s ->
            val events = BellEvents()
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            core.bellObserve(events)
            val m = BellModel(core, events.changed)
            // Nothing on the device yet; opened, Hearth's three.
            assertTrue(m.ids().isEmpty())
            m.refresh()
            m.until { it.items.size == 3 }
            assertEquals(listOf(3L, 2L, 1L), m.ids())
            assertEquals(3, m.bell.value.unread)

            // Read and deleted here: at once on the device, then on Hearth.
            m.markRead(3)
            m.delete(2)
            assertEquals(listOf(3L, 1L), m.ids())
            assertEquals(1, m.bell.value.unread)
            m.refresh()
            withTimeout(10_000) { while (core.bellWaiting() != 0u) kotlinx.coroutines.delay(20) }
            assertEquals("""[3,1]""", s.bellIds())

            // In front, the core listens: deleted on the web, gone here.
            val run = launch(kotlinx.coroutines.Dispatchers.IO) {
                try {
                    core.bellRun()
                } catch (e: CoreException) {
                    // Ended with the test.
                }
            }
            kotlinx.coroutines.delay(500)
            s.post("/standin/bell/web", """{"delete":3}""")
            m.until { it.items.map { n -> n.id } == listOf(1L) }
            // What the phone showed of 3 is to be withdrawn; of 1, unread, not.
            val shown = listOf(3L, 1L).map { ShownNotification(it, System.currentTimeMillis() - 60_000) }
            assertEquals(listOf(3L), core.bellWithdrawn(shown))
            s.post("/standin/bell/web", """{"add":"Ada shared Plans with you"}""")
            m.until { it.items.size == 2 }

            // Hearth unreachable: the delete shows at once and waits; back,
            // it is sent, and Hearth's list does not bring it back.
            s.network(false)
            m.delete(4)
            assertEquals(listOf(1L), m.ids())
            assertEquals("""[4,1]""", s.bellIds())
            s.network(true)
            withTimeout(60_000) { while (s.bellIds() != "[1]") kotlinx.coroutines.delay(100) }
            assertEquals(listOf(1L), m.ids())

            // Clear all.
            m.clearAll()
            assertTrue(m.ids().isEmpty())
            withTimeout(10_000) { while (s.bellIds() != "[]") kotlinx.coroutines.delay(50) }
            core.bellStop()
            run.join()
        }
    }
}
