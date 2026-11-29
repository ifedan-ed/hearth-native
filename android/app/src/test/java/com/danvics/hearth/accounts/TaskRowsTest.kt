package com.danvics.hearth.accounts

import com.danvics.hearth.core.DavTask
import com.danvics.hearth.core.DavWhen
import org.junit.Assert.assertEquals
import org.junit.Test
import java.time.ZoneId

/** A task to OpenTasks' row and back. */
class TaskRowsTest {
    private val rows = TaskRows(ZoneId.of("Europe/London"))
    private val stamps = DavTask(
        uid = "stamps", summary = "Buy stamps", description = "", start = null,
        due = DavWhen("2026-12-02", "", null), completed = "", status = "", priority = 0, percent = 0,
        parent = "", categories = listOf("Errands"), rrule = "",
    )

    @Test
    fun aTaskReadBackUnchangedIsTheSame() {
        assertEquals(stamps, rows.taskOf(rows.valuesOf(stamps), stamps, ""))
        assertEquals(1, rows.valuesOf(stamps)[OpenTasks.IS_ALLDAY])
        assertEquals(OpenTasks.STATUS_NEEDS_ACTION, rows.valuesOf(stamps)[OpenTasks.STATUS])
    }

    @Test
    fun doneOnTheDeviceIsCompletedWithItsTime() {
        val v = rows.valuesOf(stamps) + mapOf(OpenTasks.STATUS to OpenTasks.STATUS_COMPLETED, OpenTasks.COMPLETED to 1_796_000_000_000L)
        val done = rows.taskOf(v, stamps, "")
        assertEquals("COMPLETED", done.status)
        assertEquals("2026-11-30T00:53:20Z", done.completed)
        assertEquals(listOf("Errands"), done.categories)
    }

    @Test
    fun aTimedDueKeepsItsZone() {
        val t = stamps.copy(due = DavWhen("2026-12-02T17:00:00", "Europe/Paris", null))
        val v = rows.valuesOf(t)
        assertEquals("Europe/Paris", v[OpenTasks.TZ])
        assertEquals(t, rows.taskOf(v, t, ""))
    }
}
