package com.danvics.hearth.accounts

import android.provider.CalendarContract.Events
import com.danvics.hearth.core.DavAttendee
import com.danvics.hearth.core.DavEvent
import com.danvics.hearth.core.DavWhen
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import java.time.ZoneId

/** An event to the calendar provider's rows and back. */
class EventRowsTest {
    private val rows = EventRows(ZoneId.of("Europe/London"))

    private fun event(
        start: DavWhen,
        end: DavWhen?,
        rrule: String = "",
        duration: String = "",
    ) = DavEvent(
        uid = "e1", recurrenceId = null, summary = "Planning", location = "Room 1", description = "", start = start,
        end = end, duration = duration, rrule = rrule, exdates = emptyList(), rdates = emptyList(), status = "",
        transparent = false, alarms = listOf(10), organizer = "", attendees = emptyList(), url = "https://example.org/e1",
    )

    private fun roundTrip(e: DavEvent): DavEvent {
        val v = rows.valuesOf(e)
        return rows.eventOf(EventRows.Read(v, rows.reminders(e), e.attendees), e, null)
    }

    @Test
    fun aZonedEventIsAnInstantAndItsZone() {
        val e = event(DavWhen("2026-12-01T09:00:00", "Europe/London", null), DavWhen("2026-12-01T10:00:00", "Europe/London", null))
        val v = rows.valuesOf(e)
        assertEquals(1_796_115_600_000L, v[Events.DTSTART])
        assertEquals(1_796_119_200_000L, v[Events.DTEND])
        assertEquals("Europe/London", v[Events.EVENT_TIMEZONE])
        assertEquals(e, roundTrip(e))
    }

    @Test
    fun anOutlookZoneNameKeepsItsFormWhenTheTimeIsUnchanged() {
        val w = DavWhen("2026-12-01T09:00:00", "W. Europe Standard Time", 3600)
        val e = event(w, DavWhen("2026-12-01T10:00:00", "W. Europe Standard Time", 3600))
        assertEquals("GMT+01:00", rows.valuesOf(e)[Events.EVENT_TIMEZONE])
        assertEquals(e, roundTrip(e))
    }

    @Test
    fun aRepeatingEventHasADurationAndNoEnd() {
        val e = event(DavWhen("2026-12-01T09:00:00", "Europe/London", null), DavWhen("2026-12-01T09:30:00", "Europe/London", null), rrule = "FREQ=WEEKLY;BYDAY=TU")
        val v = rows.valuesOf(e)
        assertNull(v[Events.DTEND])
        assertEquals("P1800S", v[Events.DURATION])
        assertEquals("the base's DTEND form stays", e, roundTrip(e))
    }

    @Test
    fun anAllDayEventIsMidnightUtc() {
        val e = event(DavWhen("2026-12-24", "", null), DavWhen("2026-12-27", "", null))
        val v = rows.valuesOf(e)
        assertEquals(1, v[Events.ALL_DAY])
        assertEquals("UTC", v[Events.EVENT_TIMEZONE])
        assertEquals(e, roundTrip(e))
    }

    @Test
    fun aMovedEventIsWrittenInTheDevicesZoneAndAnAndroidDurationBecomesICalendars() {
        val base = event(DavWhen("2026-12-01T09:00:00", "Europe/London", null), null, rrule = "FREQ=DAILY", duration = "PT1H")
        val v = rows.valuesOf(base) + mapOf(Events.DTSTART to 1_796_119_200_000L, Events.DURATION to "P5400S")
        val moved = rows.eventOf(EventRows.Read(v, listOf(10), emptyList()), base, null)
        assertEquals(DavWhen("2026-12-01T10:00:00", "Europe/London", null), moved.start)
        assertEquals("PT5400S", moved.duration)
        assertEquals("what Android has no column for stays", "https://example.org/e1", moved.url)
    }

    @Test
    fun androidsOrganiserIsDroppedWithoutAttendees() {
        val e = event(DavWhen("2026-12-01T09:00:00", "UTC", null), DavWhen("2026-12-01T10:00:00", "UTC", null))
        val v = rows.valuesOf(e) + (Events.ORGANIZER to "ada@hearth.example")
        assertEquals("", rows.eventOf(EventRows.Read(v, listOf(10), emptyList()), null, null).organizer)
        val invited = listOf(DavAttendee("bo@example.org", "Bo", "accepted", "req-participant"))
        assertEquals("ada@hearth.example", rows.eventOf(EventRows.Read(v, listOf(10), invited), null, null).organizer)
    }

    @Test
    fun durations() {
        assertEquals(5400L, EventRows.parseDuration("P5400S"))
        assertEquals(93_600L, EventRows.parseDuration("P1DT2H"))
        assertEquals(-900L, EventRows.parseDuration("-PT15M"))
        assertEquals(0L, EventRows.parseDuration(null))
    }
}
