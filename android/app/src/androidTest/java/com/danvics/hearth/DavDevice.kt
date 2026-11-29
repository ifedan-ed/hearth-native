package com.danvics.hearth

import android.accounts.Account
import android.content.ContentResolver
import android.content.ContentUris
import android.content.ContentValues
import android.provider.CalendarContract
import android.provider.ContactsContract
import android.provider.ContactsContract.CommonDataKinds.Phone
import android.provider.ContactsContract.CommonDataKinds.StructuredName
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.accounts.OpenTasks
import com.danvics.hearth.accounts.SystemAccount

/**
 * What the system-account tests share: the permissions granted as the
 * person would grant them, a sync asked for and waited on, and the
 * system's stores read and written as a contacts or calendar app does.
 */
object DavDevice {
    private val instrumentation get() = InstrumentationRegistry.getInstrumentation()

    /** The contacts and calendar permissions, granted. */
    fun grant() {
        val pkg = instrumentation.targetContext.packageName
        for (p in SystemAccount.permissions(instrumentation.targetContext)) instrumentation.uiAutomation.grantRuntimePermission(pkg, p)
    }

    /** Asks for a sync of both stores and waits for it to end. */
    fun syncAndWait(account: Account) {
        val since = System.currentTimeMillis()
        SystemAccount.syncNow(instrumentation.targetContext, account)
        waitForSync(account, since)
    }

    /**
     * Waits until every store has finished a sync that started after [since]
     * (the adapters record each end: SystemAccount.synced), 90 s at most.
     * Android's own pending flag cannot be waited on: a periodic sync is
     * always pending.
     */
    fun waitForSync(account: Account, since: Long = 0) {
        val ctx = instrumentation.targetContext
        val end = System.currentTimeMillis() + 90_000
        var asked = System.currentTimeMillis()
        while (System.currentTimeMillis() < end) {
            // Android may hold a requested sync back (a sync of the account
            // removed a moment ago still ending): asked again now and then.
            if (System.currentTimeMillis() - asked > 15_000) {
                SystemAccount.syncNow(ctx, account)
                asked = System.currentTimeMillis()
            }
            val done = SystemAccount.authorities(ctx).all { a ->
                // A sync that started after [since]: one already running
                // when it was asked for may not have seen the changes.
                (SystemAccount.lastSync(ctx, account, a)?.started ?: -1) > since && !ContentResolver.isSyncActive(account, a)
            }
            if (done) return
            Thread.sleep(300)
        }
        error("the sync did not end: " + SystemAccount.authorities(ctx).map { SystemAccount.lastSync(ctx, account, it) })
    }

    /** The raw contact of [account] whose shown name is [name], not
     *  deleted (the Data view has no deleted column: it is the raw
     *  contact's). */
    fun rawContact(r: ContentResolver, account: Account, name: String): Long? {
        val ids = r.query(
            ContactsContract.Data.CONTENT_URI, arrayOf(ContactsContract.Data.RAW_CONTACT_ID),
            "${ContactsContract.RawContacts.ACCOUNT_TYPE} = ? AND ${ContactsContract.RawContacts.ACCOUNT_NAME} = ? AND " +
                "${ContactsContract.Data.MIMETYPE} = ? AND ${StructuredName.DISPLAY_NAME} = ?",
            arrayOf(account.type, account.name, StructuredName.CONTENT_ITEM_TYPE, name), null,
        )?.use { c -> buildList { while (c.moveToNext()) add(c.getLong(0)) } } ?: emptyList()
        return ids.firstOrNull { id ->
            r.query(ContentUris.withAppendedId(ContactsContract.RawContacts.CONTENT_URI, id), arrayOf(ContactsContract.RawContacts.DELETED), null, null, null)
                ?.use { c -> c.moveToFirst() && c.getInt(0) == 0 } == true
        }
    }

    /** A raw contact's phone numbers. */
    fun phones(r: ContentResolver, rawId: Long): List<String> =
        r.query(
            ContactsContract.Data.CONTENT_URI, arrayOf(Phone.NUMBER),
            "${ContactsContract.Data.RAW_CONTACT_ID} = ? AND ${ContactsContract.Data.MIMETYPE} = ?",
            arrayOf(rawId.toString(), Phone.CONTENT_ITEM_TYPE), null,
        )?.use { c -> buildList { while (c.moveToNext()) add(c.getString(0)) } } ?: emptyList()

    /** A raw contact's resource on Hearth. */
    fun sourceId(r: ContentResolver, rawId: Long): String? =
        r.query(ContentUris.withAppendedId(ContactsContract.RawContacts.CONTENT_URI, rawId), arrayOf(ContactsContract.RawContacts.SOURCE_ID), null, null, null)
            ?.use { c -> if (c.moveToFirst()) c.getString(0) else null }

    /** Makes a contact in [account], as a contacts app does. */
    fun newContact(r: ContentResolver, account: Account, name: String, phone: String): Long {
        val raw = r.insert(ContactsContract.RawContacts.CONTENT_URI, ContentValues().apply {
            put(ContactsContract.RawContacts.ACCOUNT_NAME, account.name)
            put(ContactsContract.RawContacts.ACCOUNT_TYPE, account.type)
        })!!
        val id = ContentUris.parseId(raw)
        r.insert(ContactsContract.Data.CONTENT_URI, ContentValues().apply {
            put(ContactsContract.Data.RAW_CONTACT_ID, id)
            put(ContactsContract.Data.MIMETYPE, StructuredName.CONTENT_ITEM_TYPE)
            put(StructuredName.DISPLAY_NAME, name)
        })
        r.insert(ContactsContract.Data.CONTENT_URI, ContentValues().apply {
            put(ContactsContract.Data.RAW_CONTACT_ID, id)
            put(ContactsContract.Data.MIMETYPE, Phone.CONTENT_ITEM_TYPE)
            put(Phone.NUMBER, phone)
            put(Phone.TYPE, Phone.TYPE_MOBILE)
        })
        return id
    }

    /** The account's calendars: Hearth's path to the row id. */
    fun calendars(r: ContentResolver, account: Account): Map<String, Long> =
        r.query(
            CalendarContract.Calendars.CONTENT_URI, arrayOf(CalendarContract.Calendars._SYNC_ID, CalendarContract.Calendars._ID),
            "${CalendarContract.Calendars.ACCOUNT_TYPE} = ? AND ${CalendarContract.Calendars.ACCOUNT_NAME} = ?", arrayOf(account.type, account.name), null,
        )?.use { c -> buildMap { while (c.moveToNext()) put(c.getString(0), c.getLong(1)) } } ?: emptyMap()

    /** An event as a calendar app reads it. */
    data class Ev(val id: Long, val start: Long, val location: String?)

    /** The event titled [title] in calendar [cal]. */
    fun event(r: ContentResolver, cal: Long, title: String): Ev? =
        r.query(
            CalendarContract.Events.CONTENT_URI,
            arrayOf(CalendarContract.Events._ID, CalendarContract.Events.DTSTART, CalendarContract.Events.EVENT_LOCATION),
            "${CalendarContract.Events.CALENDAR_ID} = ? AND ${CalendarContract.Events.TITLE} = ? AND ${CalendarContract.Events.DELETED} = 0",
            arrayOf(cal.toString(), title), null,
        )?.use { c -> if (c.moveToFirst()) Ev(c.getLong(0), c.getLong(1), c.getString(2)) else null }

    /** An event's reminders, minutes before. */
    fun reminders(r: ContentResolver, eventId: Long): List<Int> =
        r.query(CalendarContract.Reminders.CONTENT_URI, arrayOf(CalendarContract.Reminders.MINUTES), "${CalendarContract.Reminders.EVENT_ID} = ?", arrayOf(eventId.toString()), null)
            ?.use { c -> buildList { while (c.moveToNext()) add(c.getInt(0)) } } ?: emptyList()

    /** An event's resource on Hearth. */
    fun eventSyncId(r: ContentResolver, eventId: Long): String? =
        r.query(ContentUris.withAppendedId(CalendarContract.Events.CONTENT_URI, eventId), arrayOf(CalendarContract.Events._SYNC_ID), null, null, null)
            ?.use { c -> if (c.moveToFirst()) c.getString(0) else null }

    /** Makes an event in calendar [cal], as a calendar app does. */
    fun newEvent(r: ContentResolver, cal: Long, title: String, start: Long, end: Long, zone: String): Long =
        ContentUris.parseId(r.insert(CalendarContract.Events.CONTENT_URI, ContentValues().apply {
            put(CalendarContract.Events.CALENDAR_ID, cal)
            put(CalendarContract.Events.TITLE, title)
            put(CalendarContract.Events.DTSTART, start)
            put(CalendarContract.Events.DTEND, end)
            put(CalendarContract.Events.EVENT_TIMEZONE, zone)
        })!!)

    /** OpenTasks' tasks. */
    val TASKS: android.net.Uri = android.net.Uri.parse("content://${OpenTasks.AUTHORITY}/tasks")

    /** The account's task lists in OpenTasks: Hearth's path to the row id. */
    fun taskLists(r: ContentResolver, account: Account): Map<String, Long> =
        r.query(
            android.net.Uri.parse("content://${OpenTasks.AUTHORITY}/tasklists"), arrayOf(OpenTasks.SYNC_ID, OpenTasks.ID),
            "${OpenTasks.ACCOUNT_TYPE} = ? AND ${OpenTasks.ACCOUNT_NAME} = ?", arrayOf(account.type, account.name), null,
        )?.use { c -> buildMap { while (c.moveToNext()) put(c.getString(0), c.getLong(1)) } } ?: emptyMap()

    /** The task titled [title], as a tasks app reads it. */
    fun task(r: ContentResolver, title: String): Long? =
        r.query(TASKS, arrayOf(OpenTasks.ID), "${OpenTasks.TITLE} = ?", arrayOf(title), null)?.use { c -> if (c.moveToFirst()) c.getLong(0) else null }

    /** A task's resource on Hearth. */
    fun taskSyncId(r: ContentResolver, id: Long): String? =
        r.query(ContentUris.withAppendedId(TASKS, id), arrayOf(OpenTasks.SYNC_ID), null, null, null)?.use { c -> if (c.moveToFirst()) c.getString(0) else null }

    /** Makes a task in list [list], as a tasks app does. */
    fun newTask(r: ContentResolver, list: Long, title: String): Long =
        ContentUris.parseId(r.insert(TASKS, ContentValues().apply {
            put(OpenTasks.LIST_ID, list)
            put(OpenTasks.TITLE, title)
        })!!)
}
