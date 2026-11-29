package com.danvics.hearth.accounts

import android.provider.CalendarContract.Attendees
import android.provider.CalendarContract.Events
import com.danvics.hearth.core.DavAttendee
import com.danvics.hearth.core.DavEvent
import com.danvics.hearth.core.DavWhen
import java.time.DateTimeException
import java.time.Instant
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.ZoneId
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter

/**
 * An event and Android's calendar rows, both ways: the Events row's
 * columns, its reminders and its attendees. Plain maps, not
 * ContentValues, so the mapping is tested on the JVM.
 *
 * Times: the core gives a wall time and its zone ([DavWhen]); Android
 * stores an instant and a zone id. A row read back keeps the base's own
 * form of a time whose instant did not change (Outlook's zone names, a
 * floating time), so only what the person moved is rewritten. [device]
 * is the zone a floating time is read in (the device's own).
 */
class EventRows(private val device: ZoneId) {
    /** An Events row read back, with its reminders and attendees. */
    data class Read(val values: Map<String, Any?>, val reminders: List<Int>, val attendees: List<DavAttendee>)

    /** The Events columns of [e] (a master, a lone event or an exception). */
    fun valuesOf(e: DavEvent): Map<String, Any?> {
        val allDay = e.start.isDay()
        val start = instant(e.start)
        val out = HashMap<String, Any?>()
        out[Events.DTSTART] = start
        out[Events.ALL_DAY] = if (allDay) 1 else 0
        out[Events.EVENT_TIMEZONE] = zoneId(e.start)
        out[Events.TITLE] = e.summary
        out[Events.EVENT_LOCATION] = e.location
        out[Events.DESCRIPTION] = e.description
        out[Events.STATUS] = when (e.status) {
            "TENTATIVE" -> Events.STATUS_TENTATIVE
            "CONFIRMED" -> Events.STATUS_CONFIRMED
            "CANCELLED" -> Events.STATUS_CANCELED
            else -> null
        }
        out[Events.AVAILABILITY] = if (e.transparent) Events.AVAILABILITY_FREE else Events.AVAILABILITY_BUSY
        out[Events.HAS_ALARM] = if (e.alarms.isEmpty()) 0 else 1
        out[Events.UID_2445] = e.uid.ifEmpty { null }
        if (e.attendees.isNotEmpty()) out[Events.ORGANIZER] = e.organizer.ifEmpty { null }
        val seconds = durationSeconds(e)
        if (e.rrule.isNotEmpty() || e.rdates.isNotEmpty()) {
            // Android's rule: a repeating event has a DURATION, no DTEND.
            out[Events.RRULE] = e.rrule.ifEmpty { null }
            out[Events.RDATE] = dates(e.rdates)
            out[Events.EXDATE] = dates(e.exdates)
            out[Events.DURATION] = if (allDay) "P${maxOf(1, seconds / 86_400)}D" else "P${seconds}S"
            out[Events.DTEND] = null
        } else {
            out[Events.DTEND] = start + seconds * 1000
            out[Events.EVENT_END_TIMEZONE] = e.end?.let(::zoneId) ?: zoneId(e.start)
            out[Events.DURATION] = null
            out[Events.RRULE] = null
        }
        return out
    }

    /** Reminders of [e]: minutes before. */
    fun reminders(e: DavEvent): List<Int> = e.alarms.map { it.toInt() }

    /** Attendee rows of [e]. */
    fun attendeesOf(e: DavEvent): List<Map<String, Any?>> = e.attendees.map { a ->
        mapOf(
            Attendees.ATTENDEE_EMAIL to a.email,
            Attendees.ATTENDEE_NAME to a.name,
            Attendees.ATTENDEE_STATUS to when (a.status) {
                "accepted" -> Attendees.ATTENDEE_STATUS_ACCEPTED
                "declined" -> Attendees.ATTENDEE_STATUS_DECLINED
                "tentative" -> Attendees.ATTENDEE_STATUS_TENTATIVE
                "needs-action" -> Attendees.ATTENDEE_STATUS_INVITED
                else -> Attendees.ATTENDEE_STATUS_NONE
            },
            Attendees.ATTENDEE_TYPE to if (a.role == "opt-participant") Attendees.TYPE_OPTIONAL else Attendees.TYPE_REQUIRED,
            Attendees.ATTENDEE_RELATIONSHIP to Attendees.RELATIONSHIP_ATTENDEE,
        )
    }

    /**
     * The event in [r], made from [base] (what Hearth last sent; null for
     * one made on the device). [recurrenceId] is an exception's original
     * occurrence.
     */
    fun eventOf(r: Read, base: DavEvent?, recurrenceId: DavWhen?): DavEvent {
        val v = r.values
        val allDay = (v[Events.ALL_DAY] as? Number)?.toInt() == 1
        val startMs = (v[Events.DTSTART] as Number).toLong()
        val tz = v[Events.EVENT_TIMEZONE] as String?
        val start = base?.start?.takeIf { instant(it) == startMs && it.isDay() == allDay } ?: whenOf(startMs, tz, allDay)
        val endMs = (v[Events.DTEND] as? Number)?.toLong()
        val rowSeconds = if (endMs != null) (endMs - startMs) / 1000 else parseDuration(v[Events.DURATION] as String?)
        val (end, duration) = when {
            base != null && instant(base.start) == instant(start) && durationSeconds(base) == rowSeconds -> base.end to base.duration
            endMs != null -> whenOf(endMs, (v[Events.EVENT_END_TIMEZONE] as String?) ?: tz, allDay) to ""
            // Android writes P3600S; iCalendar wants PT3600S.
            else -> null to icalDuration(rowSeconds, allDay)
        }
        val exdates = parseDates(v[Events.EXDATE] as String?)
        val rdates = parseDates(v[Events.RDATE] as String?)
        val attendees = if (base != null && attendeesOf(base) == attendeesOf(base.copy(attendees = r.attendees))) base.attendees else r.attendees
        return DavEvent(
            uid = base?.uid ?: (v[Events.UID_2445] as String?).orEmpty(),
            recurrenceId = recurrenceId,
            summary = (v[Events.TITLE] as String?).orEmpty(),
            location = (v[Events.EVENT_LOCATION] as String?).orEmpty(),
            description = (v[Events.DESCRIPTION] as String?).orEmpty(),
            start = start,
            end = end,
            duration = duration,
            rrule = (v[Events.RRULE] as String?).orEmpty(),
            exdates = if (base != null && base.exdates.map(::instant).toSet() == exdates.toSet()) base.exdates else exdates.map { whenOf(it, "UTC", allDay) },
            rdates = if (base != null && base.rdates.map(::instant).toSet() == rdates.toSet()) base.rdates else rdates.map { whenOf(it, "UTC", allDay) },
            status = when ((v[Events.STATUS] as? Number)?.toInt()) {
                Events.STATUS_TENTATIVE -> "TENTATIVE"
                Events.STATUS_CONFIRMED -> if (base?.status == "") "" else "CONFIRMED"
                Events.STATUS_CANCELED -> "CANCELLED"
                else -> ""
            },
            transparent = (v[Events.AVAILABILITY] as? Number)?.toInt() == Events.AVAILABILITY_FREE,
            alarms = if (base != null && base.alarms.toSet() == r.reminders.map { it.toLong() }.toSet()) base.alarms else r.reminders.map { it.toLong() },
            // Android names the calendar's owner as every event's organiser;
            // only an event with attendees has one in iCalendar.
            organizer = if (attendees.isEmpty()) base?.organizer.orEmpty() else (v[Events.ORGANIZER] as String?) ?: base?.organizer.orEmpty(),
            attendees = attendees,
            url = base?.url.orEmpty(),
        )
    }

    /** The attendee of an Attendees row. */
    fun attendeeOf(row: Map<String, Any?>): DavAttendee = DavAttendee(
        email = (row[Attendees.ATTENDEE_EMAIL] as String?).orEmpty(),
        name = (row[Attendees.ATTENDEE_NAME] as String?).orEmpty(),
        status = when ((row[Attendees.ATTENDEE_STATUS] as? Number)?.toInt()) {
            Attendees.ATTENDEE_STATUS_ACCEPTED -> "accepted"
            Attendees.ATTENDEE_STATUS_DECLINED -> "declined"
            Attendees.ATTENDEE_STATUS_TENTATIVE -> "tentative"
            Attendees.ATTENDEE_STATUS_INVITED -> "needs-action"
            else -> ""
        },
        role = if ((row[Attendees.ATTENDEE_TYPE] as? Number)?.toInt() == Attendees.TYPE_OPTIONAL) "opt-participant" else "req-participant",
    )

    /** The instant of [w], milliseconds: a day at midnight UTC (Android's
     *  rule for all-day events), a time in its zone. */
    fun instant(w: DavWhen): Long {
        if (w.isDay()) return LocalDate.parse(w.local).atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli()
        return LocalDateTime.parse(w.local).atZone(zone(w)).toInstant().toEpochMilli()
    }

    /** The zone of [w]: UTC, an IANA zone, the resource's own offset for a
     *  name the zone database does not know, or (a floating time) the
     *  device's. */
    private fun zone(w: DavWhen): ZoneId = when {
        w.zone == "UTC" -> ZoneOffset.UTC
        w.zone.isEmpty() -> device
        else -> try {
            ZoneId.of(w.zone)
        } catch (e: DateTimeException) {
            w.zoneOffsetS?.let { ZoneOffset.ofTotalSeconds(it) } ?: device
        }
    }

    /** The zone id Android stores for [w]. */
    private fun zoneId(w: DavWhen): String = if (w.isDay()) "UTC" else when (val z = zone(w)) {
        is ZoneOffset -> if (z == ZoneOffset.UTC) "UTC" else "GMT${z.id}"
        else -> z.id
    }

    /** A time from Android's instant and zone id. */
    private fun whenOf(ms: Long, tz: String?, allDay: Boolean): DavWhen {
        val i = Instant.ofEpochMilli(ms)
        if (allDay) return DavWhen(i.atZone(ZoneOffset.UTC).toLocalDate().toString(), "", null)
        val z = tz?.let { runCatching { ZoneId.of(it) }.getOrNull() } ?: device
        val local = i.atZone(z).toLocalDateTime().format(LOCAL)
        val name = if (z == ZoneOffset.UTC || z.id == "UTC" || z.id == "Etc/UTC") "UTC" else z.id
        return DavWhen(local, name, null)
    }

    /** Seconds from start to end of [e] (its DTEND, else its DURATION). */
    private fun durationSeconds(e: DavEvent): Long =
        e.end?.let { (instant(it) - instant(e.start)) / 1000 } ?: parseDuration(e.duration)

    /** Seconds as an iCalendar DURATION: whole days for a day event. */
    private fun icalDuration(seconds: Long, allDay: Boolean): String =
        if (allDay && seconds % 86_400 == 0L) "P${seconds / 86_400}D" else "PT${seconds}S"

    /** A list of dates as Android stores them: UTC instants, comma-joined. */
    private fun dates(ds: List<DavWhen>): String? =
        ds.takeIf { it.isNotEmpty() }?.joinToString(",") { DateTimeFormatter.ofPattern("yyyyMMdd'T'HHmmss'Z'").withZone(ZoneOffset.UTC).format(Instant.ofEpochMilli(instant(it))) }

    /** EXDATE or RDATE as Android or a calendar app wrote it: UTC
     *  instants, or `TZID;dates`, or days. */
    private fun parseDates(s: String?): List<Long> {
        if (s.isNullOrBlank()) return emptyList()
        val (zone, list) = s.split(';', limit = 2).let { if (it.size == 2) runCatching { ZoneId.of(it[0]) }.getOrDefault(device) to it[1] else ZoneOffset.UTC to it[0] }
        return list.split(',').mapNotNull { d ->
            val t = d.trim()
            runCatching {
                when {
                    t.length == 8 -> LocalDate.parse(t, DateTimeFormatter.BASIC_ISO_DATE).atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli()
                    t.endsWith("Z") -> LocalDateTime.parse(t.dropLast(1), COMPACT).toInstant(ZoneOffset.UTC).toEpochMilli()
                    else -> LocalDateTime.parse(t, COMPACT).atZone(zone).toInstant().toEpochMilli()
                }
            }.getOrNull()
        }
    }

    companion object {
        private val LOCAL = DateTimeFormatter.ofPattern("yyyy-MM-dd'T'HH:mm:ss")
        private val COMPACT = DateTimeFormatter.ofPattern("yyyyMMdd'T'HHmmss")

        /** An iCalendar or Android DURATION (`P1D`, `PT1H30M`, `P3600S`) in
         *  seconds; 0 for none. */
        fun parseDuration(d: String?): Long {
            if (d.isNullOrBlank()) return 0
            val m = Regex("""([+-])?P(?:(\d+)W)?(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?(?:(\d+)S)?)?""").matchEntire(d.trim())
                ?: Regex("""P(\d+)S""").matchEntire(d.trim())?.let { return it.groupValues[1].toLong() }
                ?: return 0
            val g = m.groupValues
            val n = { i: Int -> g[i].ifEmpty { "0" }.toLong() }
            val s = n(2) * 604_800 + n(3) * 86_400 + n(4) * 3_600 + n(5) * 60 + n(6)
            return if (g[1] == "-") -s else s
        }
    }
}

/** A day, not a time. */
fun DavWhen.isDay(): Boolean = local.length == 10
