package com.danvics.hearth.notes

import com.danvics.hearth.MainRule
import com.danvics.hearth.StandIn
import com.danvics.hearth.platform.NotesEvents
import com.danvics.hearth.testCore
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.time.Instant
import java.time.LocalDate
import java.time.YearMonth

/** A diary in Notes over the core, against the stand-in's (whose account
 *  is in Lagos). */
class DiaryModelTest {
    @get:Rule val main = MainRule()
    @get:Rule val tmp = TemporaryFolder()

    private suspend fun until(ok: suspend () -> Boolean) = withTimeout(15_000) {
        while (!ok()) delay(50)
    }

    private suspend fun <T> onMain(block: () -> T): T = withContext(Dispatchers.Main) { block() }

    /** Half past eleven at night in London: the next day in Lagos. */
    private val late = object : NotesModel.Clock {
        override fun now() = Instant.parse("2026-12-24T23:30:00Z").toEpochMilli()
        override fun offsetMinutes(at: Long) = 0
    }

    @Test
    fun aDiaryIsMadeWrittenInAndFolded() = runBlocking {
        StandIn().use { s ->
            val events = NotesEvents()
            val core = testCore(s.origin, tmp.root)
            core.notesObserve(events)
            core.signIn("demo", "demo")
            val m = onMain { NotesModel(core, events, late) }
            until { onMain { m.count == 7 } }
            assertTrue(onMain { m.canMakeDiary })
            onMain { m.createNotebook("Diary", diary = true) }
            until { onMain { m.showsDiary } }
            assertEquals("Diary", onMain { m.scopeName })
            assertFalse("a second diary is not offered", onMain { m.canMakeDiary })
            onMain { m.refresh() }
            until { onMain { m.diary.today } == LocalDate.of(2026, 12, 25) }

            // Today's page, made and open; the month unfolded and marked.
            onMain { m.openToday() }
            until { onMain { m.open } != null }
            val month = YearMonth.of(2026, 12)
            assertEquals(setOf(25), onMain { m.diary.written(month) })
            assertEquals(listOf("2026-12-25"), onMain { m.diary.pages["2026-12"] }?.map { it.title })
            // Offline, another year's day: on the device, its year folded.
            s.network(false)
            onMain { m.openDay(LocalDate.of(2025, 3, 2)) }
            until { onMain { m.open }?.startsWith("local-") == true }
            assertEquals(listOf("2026-12", "2025-03"), onMain { m.diary.months.map { it.month } })
            assertEquals(emptySet<Int>(), onMain { m.diary.years })
            onMain { m.diary.toggle(2025); m.diary.toggle("2025-03") }
            assertEquals(listOf("2025-03-02"), onMain { m.diary.pages["2025-03"] }?.map { it.title })
            // Folded months stay as the person left them.
            onMain { m.diary.toggle("2026-12"); m.reload() }
            assertEquals(setOf("2025-03"), onMain { m.diary.pages.keys })
        }
    }

    @Test
    fun aSharedDiaryIsNotOnesOwn() = runBlocking {
        StandIn().use { s ->
            s.post("/standin/notes/diary", """{"name": "Ship's log", "readOnly": true, "pages": [["2026-12-20", "Left port"], ["Crew", "Ada"]]}""")
            val events = NotesEvents()
            val core = testCore(s.origin, tmp.root)
            core.notesObserve(events)
            core.signIn("demo", "demo")
            val m = onMain { NotesModel(core, events, late) }
            until { onMain { m.count == 9 } }
            assertTrue("one of one's own is still offered", onMain { m.canMakeDiary })
            val book = onMain { m.books }.single { it.diary }
            onMain { m.show(com.danvics.hearth.core.NoteScopeArg.Section(book.sections.single().id)) }
            assertFalse(onMain { m.diary.canEdit })
            assertEquals(listOf("Crew"), onMain { m.diary.others }.map { it.title })
            onMain { m.openDay(LocalDate.of(2026, 12, 20)) }
            until { onMain { m.open } != null }
        }
    }
}
