package com.danvics.hearth.accounts

import com.danvics.hearth.core.DavTask
import com.danvics.hearth.core.DavWhen
import java.time.Instant
import java.time.ZoneId
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter

/**
 * OpenTasks' task provider (org.dmfs.tasks), the tasks store Android lacks
 * of its own: its contract's names, written out here as the app needs no
 * library for a dozen columns (OpenTasks' TaskContract, version 1.4).
 */
object OpenTasks {
    /** The provider's authority. */
    const val AUTHORITY = "org.dmfs.tasks"

    /** The app's package (its list of tasks). */
    const val PACKAGE = "org.dmfs.tasks"

    /** Its permissions (runtime, defined by OpenTasks). */
    const val READ = "org.dmfs.permission.READ_TASKS"
    const val WRITE = "org.dmfs.permission.WRITE_TASKS"

    /** The sync adapter's own calls (no dirty marks, real deletes). */
    const val CALLER_IS_SYNCADAPTER = "caller_is_syncadapter"

    // Shared sync columns.
    const val ID = "_id"
    const val SYNC_ID = "_sync_id"
    const val SYNC1 = "sync1"

    /** The mark of a change being sent ([SENDING]). */
    const val SYNC2 = "sync2"
    const val DIRTY = "_dirty"
    const val DELETED = "_deleted"
    const val ACCOUNT_NAME = "account_name"
    const val ACCOUNT_TYPE = "account_type"

    // Task lists.
    const val LIST_NAME = "list_name"
    const val LIST_COLOR = "list_color"
    const val VISIBLE = "visible"
    const val SYNC_ENABLED = "sync_enabled"
    const val OWNER = "list_owner"

    // Tasks.
    const val LIST_ID = "list_id"
    const val TITLE = "title"
    const val DESCRIPTION = "description"
    const val STATUS = "status"
    const val PRIORITY = "priority"
    const val PERCENT_COMPLETE = "percent_complete"
    const val COMPLETED = "completed"
    const val DTSTART = "dtstart"
    const val DUE = "due"
    const val TZ = "tz"
    const val IS_ALLDAY = "is_allday"
    const val RRULE = "rrule"
    const val UID = "_uid"
    const val PARENT_ID = "parent_id"

    /** STATUS values. */
    const val STATUS_NEEDS_ACTION = 0
    const val STATUS_IN_PROCESS = 1
    const val STATUS_COMPLETED = 2
    const val STATUS_CANCELLED = 3
}

/**
 * A task and OpenTasks' Tasks row, both ways, as EventRows does for
 * events: plain maps (tested on the JVM), times as the provider keeps
 * them (an instant, a zone, all-day), and a field the row leaves as the
 * base had it keeps the base's own form. The parent is a UID here and a
 * row id in the provider: the store resolves it ([parentId], [parentUid]).
 */
class TaskRows(device: ZoneId) {
    private val times = WallTimes(device)

    /** The columns of [t] (the parent apart). */
    fun valuesOf(t: DavTask): Map<String, Any?> {
        val when_ = t.due ?: t.start
        val allDay = when_?.isDay() == true
        return mapOf(
            OpenTasks.TITLE to t.summary,
            OpenTasks.DESCRIPTION to t.description,
            OpenTasks.STATUS to when (t.status) {
                "IN-PROCESS" -> OpenTasks.STATUS_IN_PROCESS
                "COMPLETED" -> OpenTasks.STATUS_COMPLETED
                "CANCELLED" -> OpenTasks.STATUS_CANCELLED
                else -> OpenTasks.STATUS_NEEDS_ACTION
            },
            OpenTasks.PRIORITY to t.priority,
            OpenTasks.PERCENT_COMPLETE to t.percent,
            OpenTasks.COMPLETED to t.completed.takeIf { it.isNotEmpty() }?.let { Instant.parse(it).toEpochMilli() },
            OpenTasks.DTSTART to t.start?.let(times::instant),
            OpenTasks.DUE to t.due?.let(times::instant),
            OpenTasks.IS_ALLDAY to if (allDay) 1 else 0,
            OpenTasks.TZ to if (allDay || when_ == null) null else times.zone(when_).id,
            OpenTasks.RRULE to t.rrule.ifEmpty { null },
            OpenTasks.UID to t.uid.ifEmpty { null },
        )
    }

    /** The task in [v], made from [base] (null: made on the device); the
     *  parent's UID is [parent]. */
    fun taskOf(v: Map<String, Any?>, base: DavTask?, parent: String): DavTask {
        val allDay = (v[OpenTasks.IS_ALLDAY] as? Number)?.toInt() == 1
        val tz = v[OpenTasks.TZ] as String?
        fun time(col: String, old: DavWhen?): DavWhen? {
            val ms = (v[col] as? Number)?.toLong() ?: return null
            return times.keep(old, ms, tz, allDay)
        }
        val status = when ((v[OpenTasks.STATUS] as? Number)?.toInt()) {
            OpenTasks.STATUS_IN_PROCESS -> "IN-PROCESS"
            OpenTasks.STATUS_COMPLETED -> "COMPLETED"
            OpenTasks.STATUS_CANCELLED -> "CANCELLED"
            // NEEDS-ACTION is also what a task with no STATUS is written as.
            else -> if (base != null && base.status == "") "" else "NEEDS-ACTION"
        }
        val completedMs = (v[OpenTasks.COMPLETED] as? Number)?.toLong()
        return DavTask(
            uid = base?.uid ?: (v[OpenTasks.UID] as String?).orEmpty(),
            summary = (v[OpenTasks.TITLE] as String?).orEmpty(),
            description = (v[OpenTasks.DESCRIPTION] as String?).orEmpty(),
            start = time(OpenTasks.DTSTART, base?.start),
            due = time(OpenTasks.DUE, base?.due),
            completed = when {
                completedMs == null -> ""
                base != null && base.completed.isNotEmpty() && Instant.parse(base.completed).toEpochMilli() == completedMs -> base.completed
                else -> UTC.format(Instant.ofEpochMilli(completedMs))
            },
            status = status,
            priority = (v[OpenTasks.PRIORITY] as? Number)?.toInt() ?: 0,
            percent = (v[OpenTasks.PERCENT_COMPLETE] as? Number)?.toInt() ?: 0,
            parent = parent,
            categories = base?.categories.orEmpty(),
            rrule = (v[OpenTasks.RRULE] as String?).orEmpty(),
        )
    }

    private companion object {
        val UTC: DateTimeFormatter = DateTimeFormatter.ofPattern("yyyy-MM-dd'T'HH:mm:ss'Z'").withZone(ZoneOffset.UTC)
    }
}
