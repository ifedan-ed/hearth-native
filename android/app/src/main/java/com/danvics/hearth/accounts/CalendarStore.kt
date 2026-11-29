package com.danvics.hearth.accounts

import android.accounts.Account
import android.content.ContentProviderClient
import android.content.ContentProviderOperation
import android.content.ContentUris
import android.database.Cursor
import android.graphics.Color
import android.net.Uri
import android.provider.CalendarContract
import android.provider.CalendarContract.Attendees
import android.provider.CalendarContract.Calendars
import android.provider.CalendarContract.Events
import android.provider.CalendarContract.Reminders
import com.danvics.hearth.core.DavCollection
import com.danvics.hearth.core.DavEvent
import com.danvics.hearth.core.DavItem
import com.danvics.hearth.core.DavLocalChange
import com.danvics.hearth.core.DavOutcome
import com.danvics.hearth.core.DavSyncInterface
import com.danvics.hearth.core.DavWant
import java.time.ZoneId

/**
 * Hearth's calendars in Android's calendar provider, under the system
 * account: one Calendars row per Hearth calendar that holds events (its
 * _SYNC_ID the calendar's path), and per resource a master Events row
 * (_SYNC_ID the resource, SYNC_DATA1 its ETag) with its changed
 * occurrences as Android's exception rows (ORIGINAL_SYNC_ID). An
 * occurrence deleted in a calendar app (an exception marked cancelled)
 * goes to Hearth as the series' EXDATE.
 *
 * Task lists are not here: Android has no system store for tasks (the
 * app's Tasks screen shows them).
 */
class CalendarStore(private val provider: ContentProviderClient, private val account: Account) : DavStore {
    override val want = DavWant.EVENTS
    private val rows = EventRows(ZoneId.systemDefault())

    override fun accepts(c: DavCollection) = !c.addressBook && "VEVENT" in c.components

    override fun prepare(cols: List<DavCollection>) {
        val have = calendars()
        val ops = ArrayList<ContentProviderOperation>()
        for (c in cols) {
            val values = mapOf(
                Calendars.NAME to c.href,
                Calendars.CALENDAR_DISPLAY_NAME to c.name.ifEmpty { c.href.trimEnd('/').substringAfterLast('/') },
                Calendars.CALENDAR_COLOR to colorOf(c.color),
                Calendars.CALENDAR_ACCESS_LEVEL to if (c.writable) Calendars.CAL_ACCESS_OWNER else Calendars.CAL_ACCESS_READ,
            )
            val id = have[c.href]
            val b = if (id == null) {
                ContentProviderOperation.newInsert(adapter(Calendars.CONTENT_URI))
                    .withValue(Calendars.ACCOUNT_NAME, account.name).withValue(Calendars.ACCOUNT_TYPE, account.type)
                    .withValue(Calendars._SYNC_ID, c.href).withValue(Calendars.OWNER_ACCOUNT, account.name)
                    .withValue(Calendars.SYNC_EVENTS, 1).withValue(Calendars.VISIBLE, 1)
                    .withValue(Calendars.ALLOWED_REMINDERS, "${Reminders.METHOD_DEFAULT},${Reminders.METHOD_ALERT}")
                    .withValue(Calendars.ALLOWED_AVAILABILITY, "${Events.AVAILABILITY_BUSY},${Events.AVAILABILITY_FREE}")
                    .withValue(Calendars.ALLOWED_ATTENDEE_TYPES, "${Attendees.TYPE_NONE},${Attendees.TYPE_OPTIONAL},${Attendees.TYPE_REQUIRED}")
            } else {
                ContentProviderOperation.newUpdate(adapter(ContentUris.withAppendedId(Calendars.CONTENT_URI, id)))
            }
            for ((k, v) in values) b.withValue(k, v)
            ops += b.build()
        }
        // Calendars gone from Hearth go, and their events with them.
        for ((href, id) in have) if (cols.none { it.href == href }) {
            ops += ContentProviderOperation.newDelete(adapter(ContentUris.withAppendedId(Calendars.CONTENT_URI, id))).build()
        }
        apply(ops)
    }

    override fun changes(col: DavCollection, cols: List<DavCollection>, sync: DavSyncInterface): List<DavLocalChange> {
        val cal = calendars()[col.href] ?: return emptyList()
        // Each changed row stands for its series: a changed occurrence
        // sends the master and all its occurrences again.
        val dirty = query(Events.CONTENT_URI, arrayOf(Events._ID, Events.ORIGINAL_ID), "${Events.CALENDAR_ID} = ? AND ${Events.DIRTY} = 1", arrayOf(cal.toString())) { c ->
            if (c.isNull(1)) c.getLong(0) else c.getLong(1)
        }.distinct()
        return dirty.mapNotNull { masterId -> changeOf(masterId, sync) }
    }

    /** The change of the series whose master row is [id]. */
    private fun changeOf(id: Long, sync: DavSyncInterface): DavLocalChange? {
        val master = read("${Events._ID} = ?", arrayOf(id.toString())).firstOrNull() ?: return null
        val href = master.values[Events._SYNC_ID] as String?
        val etag = master.values[Events.SYNC_DATA1] as String?
        if ((master.values[Events.DELETED] as? Number)?.toInt() == 1) return DavLocalChange(id, href, etag, null)
        val base = href?.let { (sync.base(it, want) as? DavItem.Events)?.events }
        val baseMaster = base?.firstOrNull { it.recurrenceId == null }
        var event = rows.eventOf(master, baseMaster, null)
        val occurrences = ArrayList<DavEvent>()
        for (x in read("${Events.ORIGINAL_ID} = ? AND ${Events.DELETED} = 0", arrayOf(id.toString()))) {
            val originalMs = (x.values[Events.ORIGINAL_INSTANCE_TIME] as Number).toLong()
            val rid = base?.firstOrNull { it.recurrenceId?.let(rows::instant) == originalMs }?.recurrenceId
                ?: rows.eventOf(x.copy(values = x.values + (Events.DTSTART to originalMs)), null, null).start
            if ((x.values[Events.STATUS] as? Number)?.toInt() == Events.STATUS_CANCELED) {
                if (event.exdates.none { rows.instant(it) == originalMs }) event = event.copy(exdates = event.exdates + rid)
                continue
            }
            val baseX = base?.firstOrNull { it.recurrenceId?.let(rows::instant) == originalMs }
            occurrences += rows.eventOf(x, baseX, rid).copy(uid = event.uid)
        }
        return DavLocalChange(id, href, etag, DavItem.Events(listOf(event) + occurrences))
    }

    override fun apply(col: DavCollection, outcome: DavOutcome) {
        val cal = calendars()[col.href] ?: return
        val ops = ArrayList<ContentProviderOperation>()
        for (u in outcome.uploaded) {
            ops += ContentProviderOperation.newUpdate(adapter(ContentUris.withAppendedId(Events.CONTENT_URI, u.localId)))
                .withValue(Events._SYNC_ID, u.href).withValue(Events.SYNC_DATA1, u.etag).withValue(Events.DIRTY, 0).build()
            // Its occurrences are clean too; deleted ones go for good.
            ops += ContentProviderOperation.newUpdate(adapter(Events.CONTENT_URI))
                .withSelection("${Events.ORIGINAL_ID} = ?", arrayOf(u.localId.toString())).withValue(Events.DIRTY, 0).build()
            ops += ContentProviderOperation.newDelete(adapter(Events.CONTENT_URI))
                .withSelection("${Events.ORIGINAL_ID} = ? AND ${Events.DELETED} = 1", arrayOf(u.localId.toString())).build()
        }
        for (id in outcome.deleted + outcome.dropped) ops += deleteSeries(id)
        for (href in outcome.removed) masterId(cal, href)?.let { ops += deleteSeries(it) }
        apply(ops)
        val merged = outcome.uploaded.filter { it.merged }.map { Triple(it.href, it.etag, it.item) }
        for ((href, etag, item) in merged + outcome.changed.map { Triple(it.href, it.etag, it.item) }) {
            val events = (item as? DavItem.Events)?.events ?: continue
            write(cal, href, etag, events)
        }
    }

    /** Writes a resource's series: the master in place (or new), its
     *  reminders, attendees and occurrences replaced. */
    private fun write(cal: Long, href: String, etag: String, events: List<DavEvent>) {
        val master = events.firstOrNull { it.recurrenceId == null } ?: events.first()
        val ops = ArrayList<ContentProviderOperation>()
        val id = masterId(cal, href)
        val at: Int
        if (id != null) {
            ops += ContentProviderOperation.newDelete(adapter(Events.CONTENT_URI)).withSelection("${Events.ORIGINAL_ID} = ?", arrayOf(id.toString())).build()
            ops += ContentProviderOperation.newDelete(adapter(Reminders.CONTENT_URI)).withSelection("${Reminders.EVENT_ID} = ?", arrayOf(id.toString())).build()
            ops += ContentProviderOperation.newDelete(adapter(Attendees.CONTENT_URI)).withSelection("${Attendees.EVENT_ID} = ?", arrayOf(id.toString())).build()
            val b = ContentProviderOperation.newUpdate(adapter(ContentUris.withAppendedId(Events.CONTENT_URI, id)))
            for ((k, v) in rows.valuesOf(master)) b.withValue(k, v)
            ops += b.withValue(Events.SYNC_DATA1, etag).withValue(Events.DIRTY, 0).build()
            at = -1
        } else {
            at = ops.size
            val b = ContentProviderOperation.newInsert(adapter(Events.CONTENT_URI))
            // A new row names only what it has: nulls are for clearing.
            for ((k, v) in rows.valuesOf(master)) if (v != null) b.withValue(k, v)
            ops += b.withValue(Events.CALENDAR_ID, cal).withValue(Events._SYNC_ID, href).withValue(Events.SYNC_DATA1, etag).build()
        }
        val owner = { b: ContentProviderOperation.Builder, col: String ->
            if (id != null) b.withValue(col, id) else b.withValueBackReference(col, at)
        }
        children(ops, master, owner)
        for (x in events.filter { it.recurrenceId != null }) {
            val b = ContentProviderOperation.newInsert(adapter(Events.CONTENT_URI))
            for ((k, v) in rows.valuesOf(x.copy(rrule = "", rdates = emptyList(), exdates = emptyList()))) if (v != null) b.withValue(k, v)
            b.withValue(Events.CALENDAR_ID, cal).withValue(Events.ORIGINAL_SYNC_ID, href)
                .withValue(Events.ORIGINAL_INSTANCE_TIME, rows.instant(x.recurrenceId!!))
                .withValue(Events.ORIGINAL_ALL_DAY, if (master.start.isDay()) 1 else 0)
            val xat = ops.size
            ops += b.build()
            children(ops, x) { cb, colName -> cb.withValueBackReference(colName, xat) }
        }
        apply(ops)
    }

    /** The reminders and attendees of [e], tied to their event by [owner]. */
    private fun children(ops: MutableList<ContentProviderOperation>, e: DavEvent, owner: (ContentProviderOperation.Builder, String) -> ContentProviderOperation.Builder) {
        for (m in rows.reminders(e)) {
            ops += owner(ContentProviderOperation.newInsert(adapter(Reminders.CONTENT_URI)), Reminders.EVENT_ID)
                .withValue(Reminders.MINUTES, m).withValue(Reminders.METHOD, Reminders.METHOD_ALERT).build()
        }
        for (a in rows.attendeesOf(e)) {
            val b = owner(ContentProviderOperation.newInsert(adapter(Attendees.CONTENT_URI)), Attendees.EVENT_ID)
            for ((k, v) in a) b.withValue(k, v)
            ops += b.build()
        }
    }

    private fun deleteSeries(id: Long): List<ContentProviderOperation> = listOf(
        ContentProviderOperation.newDelete(adapter(Events.CONTENT_URI)).withSelection("${Events.ORIGINAL_ID} = ?", arrayOf(id.toString())).build(),
        ContentProviderOperation.newDelete(adapter(ContentUris.withAppendedId(Events.CONTENT_URI, id))).build(),
    )

    private fun masterId(cal: Long, href: String): Long? =
        query(Events.CONTENT_URI, arrayOf(Events._ID), "${Events.CALENDAR_ID} = ? AND ${Events._SYNC_ID} = ?", arrayOf(cal.toString(), href)) { it.getLong(0) }.firstOrNull()

    /** The account's calendars: path to row id. */
    private fun calendars(): Map<String, Long> =
        query(Calendars.CONTENT_URI, arrayOf(Calendars._ID, Calendars._SYNC_ID), null, null) { c -> c.getString(1) to c.getLong(0) }
            .filter { it.first != null }.toMap()

    /** Events rows with their reminders and attendees. */
    private fun read(where: String, args: Array<String>): List<EventRows.Read> {
        val ids = ArrayList<Long>()
        val values = query(Events.CONTENT_URI, EVENT_COLUMNS, where, args) { c ->
            ids += c.getLong(0)
            EVENT_COLUMNS.withIndex().associate { (i, n) -> n to valueOf(c, i) }
        }
        return values.mapIndexed { i, v ->
            val id = ids[i].toString()
            val reminders = query(Reminders.CONTENT_URI, arrayOf(Reminders.MINUTES), "${Reminders.EVENT_ID} = ?", arrayOf(id), account = false) { it.getInt(0) }
            val attendees = query(Attendees.CONTENT_URI, ATTENDEE_COLUMNS, "${Attendees.EVENT_ID} = ? AND ${Attendees.ATTENDEE_RELATIONSHIP} != ?", arrayOf(id, Attendees.RELATIONSHIP_ORGANIZER.toString()), account = false) { c ->
                rows.attendeeOf(ATTENDEE_COLUMNS.withIndex().associate { (j, n) -> n to valueOf(c, j) })
            }
            EventRows.Read(v, reminders, attendees)
        }
    }

    private fun valueOf(c: Cursor, i: Int): Any? = when (c.getType(i)) {
        Cursor.FIELD_TYPE_INTEGER -> c.getLong(i)
        Cursor.FIELD_TYPE_NULL -> null
        else -> c.getString(i)
    }

    /** The account's rows of [uri] (Reminders and Attendees have no
     *  account columns: [account] false). */
    private fun <T> query(uri: Uri, cols: Array<String>, where: String?, args: Array<String>?, account: Boolean = true, read: (Cursor) -> T): List<T> {
        val (sel, a) = if (account) {
            ("${Events.ACCOUNT_TYPE} = ? AND ${Events.ACCOUNT_NAME} = ?" + (where?.let { " AND ($it)" } ?: "")) to
                (arrayOf(this.account.type, this.account.name) + (args ?: emptyArray()))
        } else {
            where to args
        }
        return provider.query(adapter(uri), cols, sel, a, null)?.use { c -> buildList { while (c.moveToNext()) add(read(c)) } } ?: emptyList()
    }

    private fun apply(ops: List<ContentProviderOperation>) {
        for (chunk in ops.chunked(BATCH)) provider.applyBatch(ArrayList(chunk))
    }

    /** [uri] as the sync adapter's: no DIRTY marks, real deletes. */
    private fun adapter(uri: Uri): Uri = uri.buildUpon()
        .appendQueryParameter(CalendarContract.CALLER_IS_SYNCADAPTER, "true")
        .appendQueryParameter(Calendars.ACCOUNT_NAME, account.name)
        .appendQueryParameter(Calendars.ACCOUNT_TYPE, account.type)
        .build()

    private fun colorOf(hex: String): Int = runCatching { Color.parseColor(hex) }.getOrDefault(DEFAULT_COLOR)

    private companion object {
        /** Operations per batch. */
        const val BATCH = 300

        /** A calendar with no colour of its own: Hearth's default calendar
         *  colour (pim.EnsureDefaults). */
        val DEFAULT_COLOR = 0xFF0082C9.toInt()

        val EVENT_COLUMNS = arrayOf(
            Events._ID, Events._SYNC_ID, Events.SYNC_DATA1, Events.DELETED, Events.DTSTART, Events.DTEND, Events.DURATION,
            Events.EVENT_TIMEZONE, Events.EVENT_END_TIMEZONE, Events.ALL_DAY, Events.RRULE, Events.RDATE, Events.EXDATE,
            Events.TITLE, Events.EVENT_LOCATION, Events.DESCRIPTION, Events.STATUS, Events.AVAILABILITY, Events.ORGANIZER,
            Events.UID_2445, Events.ORIGINAL_INSTANCE_TIME,
        )
        val ATTENDEE_COLUMNS = arrayOf(
            Attendees.ATTENDEE_EMAIL, Attendees.ATTENDEE_NAME, Attendees.ATTENDEE_STATUS, Attendees.ATTENDEE_TYPE,
        )
    }
}
