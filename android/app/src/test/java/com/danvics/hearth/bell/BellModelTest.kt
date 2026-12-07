package com.danvics.hearth.bell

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

/** The bell through its model, against the stand-in: the list, its marks, and the count told on. */
class BellModelTest {
    @get:Rule val main = MainRule()
    @get:Rule val tmp = TemporaryFolder()

    @Test
    fun theListTheMarksAndTheCount() = runBlocking {
        StandIn().use { s ->
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            val told = mutableListOf<Int>()
            val m = BellModel(core) { told.add(it) }
            m.load()
            withTimeout(10_000) { m.bell.first { it.items.size == 3 } }
            assertEquals(listOf(3L, 2L, 1L), m.bell.value.items.map { it.id })
            m.markRead(3)
            withTimeout(10_000) { m.bell.first { it.unread == 2 } }
            m.markAllRead()
            withTimeout(10_000) { m.bell.first { it.unread == 0 } }
            assertEquals(listOf(3, 2, 0), told)
        }
    }
}
