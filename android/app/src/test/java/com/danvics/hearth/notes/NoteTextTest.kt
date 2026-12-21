package com.danvics.hearth.notes

import com.danvics.hearth.core.NoteGroup
import com.danvics.hearth.core.NoteRow
import com.danvics.hearth.core.NoteStamp
import org.junit.Assert.assertEquals
import org.junit.Test
import java.util.Locale

/** How the lists write their groups and times. */
class NoteTextTest {
    private fun row(id: String, group: NoteGroup, stamp: NoteStamp = NoteStamp.DATE, at: Long = 0) =
        NoteRow(id, id, "", at, at, 1, "Notes", 1, "Personal", group == NoteGroup.Pinned, group, stamp)

    @Test
    fun rowsAreCutIntoTheirGroupsInOrder() {
        val rows = listOf(row("a", NoteGroup.Pinned), row("b", NoteGroup.Today), row("c", NoteGroup.Today), row("d", NoteGroup.Month(10u)), row("e", NoteGroup.Year(2024)))
        val g = NoteText.groups(rows)
        assertEquals(listOf(NoteGroup.Pinned, NoteGroup.Today, NoteGroup.Month(10u), NoteGroup.Year(2024)), g.map { it.first })
        assertEquals(listOf("b", "c"), g[1].second.map { it.id })
        assertEquals("October", NoteText.heading(NoteGroup.Month(10u), { "" }, Locale.UK))
        assertEquals("2024", NoteText.heading(NoteGroup.Year(2024), { "" }, Locale.UK))
        assertEquals("Today", NoteText.heading(NoteGroup.Today, { "Today" }, Locale.UK))
    }

    @Test
    fun aNewPageIsRevealedAfterPinnedRowsAndGroupHeadings() {
        val groups = NoteText.groups(listOf(
            row("a", NoteGroup.Pinned), row("b", NoteGroup.Pinned),
            row("new", NoteGroup.Today), row("older", NoteGroup.Today),
            row("week", NoteGroup.Previous7),
        ))
        assertEquals(3, NoteText.revealIndex(groups, "new")) // Today and its first row
        assertEquals(5, NoteText.revealIndex(groups, "older"))
        assertEquals(6, NoteText.revealIndex(groups, "week"))
        assertEquals(null, NoteText.revealIndex(groups, "missing"))
    }

    @Test
    fun timesAsTheirStampSays() {
        // 2026-11-29 21:50 UTC, a Sunday.
        val at = 1_795_989_000_000L
        assertEquals("9:50 PM", NoteText.stamp(row("a", NoteGroup.Today, NoteStamp.TIME, at), 0, false, Locale.US))
        assertEquals("22:50", NoteText.stamp(row("a", NoteGroup.Today, NoteStamp.TIME, at), 60, true, Locale.UK))
        assertEquals("Sunday", NoteText.stamp(row("a", NoteGroup.Previous7, NoteStamp.WEEKDAY, at), 0, false, Locale.US))
        assertEquals("11/29/26", NoteText.stamp(row("a", NoteGroup.Previous30, NoteStamp.DATE, at), 0, false, Locale.US))
    }
}
