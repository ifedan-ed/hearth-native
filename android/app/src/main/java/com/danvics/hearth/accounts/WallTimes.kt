package com.danvics.hearth.accounts

import com.danvics.hearth.core.DavWhen
import java.time.DateTimeException
import java.time.Instant
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.ZoneId
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter

/**
 * The core's times ([DavWhen]: a wall time and its zone) and Android's
 * (an instant, a zone id, all-day), both ways, for events and tasks.
 * [device] is the zone a floating time is read in (the device's own).
 */
class WallTimes(private val device: ZoneId) {
    /** The instant of [w], milliseconds: a day at midnight UTC (Android's
     *  rule for all-day items), a time in its zone. */
    fun instant(w: DavWhen): Long {
        if (w.isDay()) return LocalDate.parse(w.local).atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli()
        return LocalDateTime.parse(w.local).atZone(zone(w)).toInstant().toEpochMilli()
    }

    /** The zone of [w]: UTC, an IANA zone, the resource's own offset for a
     *  name the zone database does not know (Outlook's), or (a floating
     *  time) the device's. */
    fun zone(w: DavWhen): ZoneId = when {
        w.zone == "UTC" -> ZoneOffset.UTC
        w.zone.isEmpty() -> device
        else -> try {
            ZoneId.of(w.zone)
        } catch (e: DateTimeException) {
            w.zoneOffsetS?.let { ZoneOffset.ofTotalSeconds(it) } ?: device
        }
    }

    /** The zone id Android stores for [w]. */
    fun zoneId(w: DavWhen): String = if (w.isDay()) "UTC" else when (val z = zone(w)) {
        is ZoneOffset -> if (z == ZoneOffset.UTC) "UTC" else "GMT${z.id}"
        else -> z.id
    }

    /** A time from Android's instant and zone id. */
    fun whenOf(ms: Long, tz: String?, allDay: Boolean): DavWhen {
        val i = Instant.ofEpochMilli(ms)
        if (allDay) return DavWhen(i.atZone(ZoneOffset.UTC).toLocalDate().toString(), "", null)
        val z = tz?.let { runCatching { ZoneId.of(it) }.getOrNull() } ?: device
        val name = if (z == ZoneOffset.UTC || z.id == "UTC" || z.id == "Etc/UTC") "UTC" else z.id
        return DavWhen(i.atZone(z).toLocalDateTime().format(LOCAL), name, null)
    }

    /** [old] when it is the same instant (and kind) as [ms], else [ms] as
     *  a new time: an unmoved time keeps the resource's own form. */
    fun keep(old: DavWhen?, ms: Long, tz: String?, allDay: Boolean): DavWhen =
        old?.takeIf { instant(it) == ms && it.isDay() == allDay } ?: whenOf(ms, tz, allDay)

    private companion object {
        val LOCAL: DateTimeFormatter = DateTimeFormatter.ofPattern("yyyy-MM-dd'T'HH:mm:ss")
    }
}

/** A day, not a time. */
fun DavWhen.isDay(): Boolean = local.length == 10
