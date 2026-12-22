package com.danvics.hearth.tasks

import com.danvics.hearth.MainRule
import com.danvics.hearth.StandIn
import com.danvics.hearth.core.TaskDue
import com.danvics.hearth.core.TaskEditArg
import com.danvics.hearth.core.TaskGroupKind
import com.danvics.hearth.core.TaskViewArg
import com.danvics.hearth.platform.TasksEvents
import com.danvics.hearth.testCore
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZoneOffset
import java.util.Locale

/** Tasks' model over the core, against the stand-in's tasks. */
class TasksModelTest {
    @get:Rule val main = MainRule()
    @get:Rule val tmp = TemporaryFolder()

    private suspend fun until(ok: suspend () -> Boolean) = withTimeout(15_000) {
        while (!ok()) delay(50)
    }

    private suspend fun <T> onMain(block: () -> T): T = withContext(Dispatchers.Main) { block() }

    /** UTC, so the stand-in's days (UTC) are the model's. */
    private val utc = object : TasksModel.Clock {
        override fun now() = System.currentTimeMillis()
        override fun offsetMinutes(at: Long) = 0
        override fun zone() = "UTC"
    }

    private fun TasksModel.rows() = data.groups.flatMap { it.rows }

    @Test
    fun quickAddCompleteMoveAndOffline() = runBlocking {
        StandIn().use { s ->
            val events = TasksEvents()
            val core = testCore(s.origin, tmp.root)
            core.tasksObserve(events)
            core.signIn("demo", "demo")
            val m = onMain { TasksModel(core, events, utc) }
            // Hearth's tasks arrive behind the (empty) first read.
            until { onMain { m.nav.inbox } != null }
            val today = onMain { m.data }
            assertEquals(TaskGroupKind.Overdue, today.groups.first().kind)
            assertEquals("Pay rent", today.groups.first().rows.first().summary)
            assertEquals(3, onMain { m.nav.today }.toInt())

            // Quick add: Hearth reads the line as it is typed; Enter adds
            // it where the reading says, shown at once.
            onMain { m.typed("Buy milk tomorrow #Errands /Shops p1") }
            until { onMain { m.reading } != null }
            val r = onMain { m.reading }!!
            assertEquals("Buy milk", r.title)
            assertEquals(1, r.due?.dayOffset)
            assertEquals(listOf("date", "list", "section", "priority"), r.spans.map { it.kind })
            val id = onMain { m.add() }
            assertNotNull(id)
            assertEquals("", onMain { m.quick })
            onMain { m.show(TaskViewArg.List(502)) }
            val milk = onMain { m.rows() }.first { it.summary == "Buy milk" }
            assertEquals(Triple("Shops", 1, 1.toUByte()), Triple(milk.section, milk.due?.dayOffset, milk.priority))
            // Hearth's id once it is sent (the app's run loop sends at
            // once; here a refresh does).
            onMain { m.refresh() }
            until { onMain { m.rows() }.any { it.summary == "Buy milk" && it.onHearth } }

            // Complete it: seen ticked for a moment, then it leaves the
            // open rows. Taken back it is open again; done again, it stays.
            val undos = java.util.concurrent.LinkedBlockingQueue<TasksModel.Undoable>()
            val listening = launch(Dispatchers.Main) { m.undoable.collect { undos.add(it) } }
            fun milkRow() = m.rows().firstOrNull { it.summary == "Buy milk" }
            onMain { m.complete(milkRow()!!, true) }
            assertTrue(onMain { milkRow()!!.id in m.ticked })
            assertEquals(1, onMain { m.nav.doneToday }.toInt())
            until { onMain { milkRow() } == null }
            until { undos.isNotEmpty() }
            onMain { m.undo(undos.take()) }
            assertTrue(onMain { milkRow()!! }.let { !it.done && it.due?.dayOffset == 1 })
            onMain { m.complete(milkRow()!!, true) }
            until { onMain { milkRow() } == null }
            until { undos.isNotEmpty() }
            undos.clear()

            // A task with subtasks takes them with it, and brings them back.
            onMain { m.show(TaskViewArg.List(503)) }
            onMain { m.complete(m.rows().first { it.summary == "Plan the offsite" }, true) }
            until { onMain { m.rows() }.isEmpty() }
            until { undos.isNotEmpty() }
            onMain { m.undo(undos.take()) }
            assertEquals(3, onMain { m.rows() }.count { !it.done })

            // Put off by a day, at its own time; taken back.
            onMain { m.show(TaskViewArg.Today) }
            onMain { m.postpone(m.rows().first { it.summary == "Call the bank" }) }
            assertTrue(onMain { m.rows() }.none { it.summary == "Call the bank" })
            until { undos.isNotEmpty() }
            assertEquals(TasksModel.Undoable.Kind.Moved(1), undos.peek()!!.kind)
            onMain { m.undo(undos.take()) }
            assertEquals(false, onMain { m.rows() }.first { it.summary == "Call the bank" }.due?.allDay)

            // A folded heading's rows have no place in the list.
            val rent = onMain { m.rows() }.first { it.summary == "Pay rent" }.id
            assertEquals(1, onMain { m.itemIndex(rent) })
            onMain { m.fold("overdue") }
            assertNull(onMain { m.itemIndex(rent) })
            onMain { m.fold("overdue") }
            listening.cancel()
            onMain { m.show(TaskViewArg.List(502)) }
            onMain { m.showFinished(true) }
            assertTrue(onMain { m.rows() }.first { it.summary == "Buy milk" }.done)
            onMain { m.showFinished(false) }

            // Into another section through its sheet.
            val stamps = onMain { m.rows() }.first { it.summary == "Buy stamps" }
            onMain { m.openTask(stamps.id) }
            assertEquals(listOf("Shops", "Phone"), onMain { m.detail }!!.sections)
            onMain { m.update(stamps.id, TaskEditArg(null, null, null, null, null, "Phone", "")) }
            val phone = onMain { m.data }.groups.first { it.kind == TaskGroupKind.Section("Phone") }
            assertTrue(phone.rows.any { it.summary == "Buy stamps" })
            onMain { m.openTask(null) }

            // Sections: add, rename (its tasks go with it).
            onMain { m.addSection("Garden") }
            assertEquals(listOf("Shops", "Phone", "Garden"), onMain { m.sections })
            onMain { m.renameSection("Phone", "Calls") }
            val calls = onMain { m.data }.groups.first { it.kind == TaskGroupKind.Section("Calls") }
            assertTrue(calls.rows.any { it.summary == "Buy stamps" })

            // Offline: no reading, the line as typed, shown at once; sent
            // and read by Hearth once it is back.
            onMain { m.refresh() }
            until { core.tasksWaiting() == 0u }
            s.network(false)
            onMain { m.show(TaskViewArg.All) }
            onMain { m.typed("Ring Ada tomorrow") }
            delay(TasksModel.PARSE_AFTER_MS * 4)
            assertNull(onMain { m.reading })
            onMain { m.add() }
            assertTrue(onMain { m.rows() }.any { it.summary == "Ring Ada tomorrow" && !it.onHearth })
            // The screen brings the added row into sight by its place
            // among the list's items (headings counted).
            val local = onMain { m.added }!!
            assertTrue(local.startsWith("local-"))
            val place = onMain {
                var i = 0
                m.data.groups.firstNotNullOf { g ->
                    if (g.kind != TaskGroupKind.Plain) i++
                    g.rows.firstNotNullOfOrNull { r -> (i++).takeIf { r.id == local } }
                }
            }
            assertEquals(place, onMain { m.itemIndex(local) })
            assertNull(onMain { m.itemIndex("not-here") })
            onMain { m.refresh() }
            until { onMain { m.offline } }
            s.network(true)
            onMain { m.refresh() }
            // The row is Hearth's as soon as the send is taken in; the
            // refresh reads Hearth again after that and only then says
            // it is reachable.
            until { onMain { m.rows() }.any { it.summary == "Ring Ada" && it.onHearth } }
            assertEquals(1, onMain { m.rows() }.first { it.summary == "Ring Ada" }.due?.dayOffset)
            // The added task follows its rename to Hearth's id.
            until { onMain { m.added } != local }
            assertNotNull(onMain { m.itemIndex(m.added!!) })
            until { !onMain { m.offline } }
        }
    }

    @Test
    fun dayWordsAndDues() {
        val words = TaskText.Words("Today", "Tomorrow", "Yesterday")
        val today = LocalDate.of(2026, 12, 3)
        assertEquals("Today", TaskText.day(0, today, words, Locale.UK))
        assertEquals("Tomorrow", TaskText.day(1, today, words, Locale.UK))
        assertEquals("Saturday", TaskText.day(2, today, words, Locale.UK))
        assertEquals("10 Dec", TaskText.day(7, today, words, Locale.UK))
        assertEquals("3 Jan 2027", TaskText.day(31, today, words, Locale.UK))
        // Under a day's heading the day is not said again; put off, a task
        // goes to tomorrow, or a day past its own later one.
        fun due(offset: Int, allDay: Boolean) = TaskDue(offset, allDay, if (allDay) 0 else 1_796_286_600_000, false)
        assertEquals("", TaskText.under(0, due(0, true), today, words, ZoneOffset.UTC, locale = Locale.UK))
        assertEquals("08:30", TaskText.under(0, due(0, false), today, words, ZoneOffset.UTC, locale = Locale.UK))
        assertEquals("Tomorrow", TaskText.under(0, due(1, true), today, words, ZoneOffset.UTC, locale = Locale.UK))
        assertEquals(listOf(1, 1, 1, 5), listOf(null, due(-3, true), due(0, true), due(4, true)).map(TaskText::postponed))
        // The days offered: Friday's and Saturday's weekend is a tap away already.
        fun third(d: LocalDate) = TaskText.quickDays(d)[2].let { it.name to it.day.dayOfMonth }
        assertEquals(TaskText.QuickDay.Name.Weekend to 5, third(today))
        assertEquals(TaskText.QuickDay.Name.NextWeek to 7, third(LocalDate.of(2026, 12, 4)))
        assertEquals(TaskText.QuickDay.Name.NextWeek to 7, third(LocalDate.of(2026, 12, 5)))
        assertEquals(TaskText.QuickDay.Name.Weekend to 12, third(LocalDate.of(2026, 12, 6)))
        // Hearth's dues: a day, or a moment in UTC.
        assertEquals("2026-12-03", TaskText.dueOf(today, null, ZoneOffset.UTC))
        assertEquals("2026-12-03T08:00:00Z", TaskText.dueOf(today, LocalTime.of(9, 0), ZoneOffset.ofHours(1)))
        assertEquals(today to LocalTime.of(9, 0), TaskText.split("2026-12-03T08:00:00Z", ZoneOffset.ofHours(1)))
        assertEquals(today to null, TaskText.split("2026-12-03"))
        assertEquals(listOf(1L, 5L, 9L, 0L), listOf(1, 2, 3, 0).map(TaskText::priorityOf))
        assertEquals(listOf(1, 2, 3, 0), listOf(1L, 5L, 9L, 0L).map(TaskText::level))
    }
}
