package com.danvics.hearth.accounts

import android.accounts.Account
import android.content.ContentProviderClient
import android.content.ContentProviderOperation
import android.content.ContentUris
import android.content.ContentValues
import android.content.OperationApplicationException
import android.database.Cursor
import android.graphics.Color
import android.net.Uri
import com.danvics.hearth.core.DavCollection
import com.danvics.hearth.core.DavItem
import com.danvics.hearth.core.DavLocalChange
import com.danvics.hearth.core.DavOutcome
import com.danvics.hearth.core.DavSyncInterface
import com.danvics.hearth.core.DavWant
import java.time.ZoneId

/**
 * Hearth's task lists in OpenTasks' provider, when OpenTasks is on the
 * device (Android has no tasks store of its own, and the app shows no
 * tasks itself): one task list per Hearth calendar that holds tasks (its
 * _SYNC_ID the calendar's path), one task per resource (_SYNC_ID the
 * resource, SYNC1 its ETag). A subtask's parent is the parent's row in
 * the provider and its UID on Hearth.
 */
class TasksStore(private val provider: ContentProviderClient, private val account: Account) : DavStore {
    override val want = DavWant.TASKS
    private val rows = TaskRows(ZoneId.systemDefault())
    private val listsUri = Uri.parse("content://${OpenTasks.AUTHORITY}/tasklists")
    private val tasksUri = Uri.parse("content://${OpenTasks.AUTHORITY}/tasks")

    override fun accepts(c: DavCollection) = !c.addressBook && "VTODO" in c.components

    override fun prepare(cols: List<DavCollection>) {
        val have = lists()
        val ops = ArrayList<ContentProviderOperation>()
        for (c in cols) {
            val id = have[c.href]
            val b = if (id == null) {
                ContentProviderOperation.newInsert(adapter(listsUri))
                    .withValue(OpenTasks.ACCOUNT_NAME, account.name).withValue(OpenTasks.ACCOUNT_TYPE, account.type)
                    .withValue(OpenTasks.SYNC_ID, c.href).withValue(OpenTasks.OWNER, account.name)
                    .withValue(OpenTasks.VISIBLE, 1).withValue(OpenTasks.SYNC_ENABLED, 1)
            } else {
                ContentProviderOperation.newUpdate(adapter(ContentUris.withAppendedId(listsUri, id)))
            }
            ops += b.withValue(OpenTasks.LIST_NAME, c.name.ifEmpty { c.href.trimEnd('/').substringAfterLast('/') })
                .withValue(OpenTasks.LIST_COLOR, runCatching { Color.parseColor(c.color) }.getOrDefault(DEFAULT_COLOR)).build()
        }
        for ((href, id) in have) if (cols.none { it.href == href }) {
            ops += ContentProviderOperation.newDelete(adapter(ContentUris.withAppendedId(listsUri, id))).build()
        }
        apply(ops)
    }

    override fun changes(col: DavCollection, cols: List<DavCollection>, sync: DavSyncInterface): List<DavLocalChange> {
        val list = lists()[col.href] ?: return emptyList()
        // Every dirty task is marked as being sent (sync2) and made clean
        // before any is read: an edit from here on makes it dirty again.
        provider.update(
            adapter(tasksUri), ContentValues().apply { put(OpenTasks.DIRTY, 0); put(OpenTasks.SYNC2, SENDING) },
            "${OpenTasks.LIST_ID} = ? AND ${OpenTasks.DIRTY} = 1 AND ${OpenTasks.DELETED} = 0", arrayOf(list.toString()),
        )
        // A task not yet on Hearth is given its UID in its row, once and
        // before it is sent.
        for (t in read(list)) if (t.marked && t.href == null && t.values[OpenTasks.UID] == null) {
            provider.update(adapter(ContentUris.withAppendedId(tasksUri, t.id)), ContentValues().apply { put(OpenTasks.UID, newUid()) }, null, null)
        }
        val all = read(list)
        return all.filter { it.marked || it.deleted }.map { t ->
            if (t.deleted) return@map DavLocalChange(t.id, t.href, t.etag, null)
            val base = t.href?.let { (sync.base(it, want) as? DavItem.Task)?.task }
            val parentUid = all.firstOrNull { it.id == t.parent }?.let { p -> p.values[OpenTasks.UID] as String? }.orEmpty()
            DavLocalChange(t.id, t.href, t.etag, DavItem.Task(rows.taskOf(t.values, base, parentUid)))
        }
    }

    override fun apply(col: DavCollection, outcome: DavOutcome): List<String> {
        val list = lists()[col.href] ?: return emptyList()
        val keptBack = ArrayList<String>()
        val ops = ArrayList<ContentProviderOperation>()
        for (u in outcome.uploaded) {
            // Hearth has what was sent: the mark goes. The dirty flag is
            // left alone: set, it is an edit made since.
            val b = ContentProviderOperation.newUpdate(adapter(ContentUris.withAppendedId(tasksUri, u.localId)))
                .withValue(OpenTasks.SYNC_ID, u.href).withValue(OpenTasks.SYNC1, u.etag).withValue(OpenTasks.SYNC2, null)
            (u.item as? DavItem.Task)?.task?.let { t -> b.withValue(OpenTasks.UID, t.uid) }
            ops += b.build()
        }
        for (id in outcome.deleted + outcome.dropped) ops += ContentProviderOperation.newDelete(adapter(ContentUris.withAppendedId(tasksUri, id))).build()
        for (href in outcome.removed) {
            // Removed on Hearth; a task with an edit of its own stays,
            // and the next sync makes it on Hearth again.
            ops += ContentProviderOperation.newDelete(adapter(tasksUri))
                .withSelection(
                    "${OpenTasks.LIST_ID} = ? AND ${OpenTasks.SYNC_ID} = ? AND ${OpenTasks.DIRTY} = 0 AND ${OpenTasks.SYNC2} IS NULL",
                    arrayOf(list.toString(), href),
                ).build()
        }
        apply(ops)
        // Hearth's new and changed tasks (and merged edits), then their
        // parents, once every task of the list has its row.
        val incoming = outcome.changed.map { it.href to it } +
            outcome.uploaded.filter { it.merged }.map { it.href to com.danvics.hearth.core.DavRemote(it.href, it.etag, it.item) }
        val byHref = read(list).associateBy { it.href }
        val writes = ArrayList<ContentProviderOperation>()
        for ((href, r) in incoming) {
            val task = (r.item as? DavItem.Task)?.task ?: continue
            val id = byHref[href]?.id
            val b = if (id == null) {
                // Clean from the start: OpenTasks marks a new row dirty
                // even for its sync adapter unless told otherwise.
                ContentProviderOperation.newInsert(adapter(tasksUri)).withValue(OpenTasks.LIST_ID, list).withValue(OpenTasks.SYNC_ID, href)
                    .withValue(OpenTasks.DIRTY, 0)
            } else {
                ContentProviderOperation.newUpdate(adapter(ContentUris.withAppendedId(tasksUri, id)))
            }
            for ((k, v) in rows.valuesOf(task)) if (v != null || id != null) b.withValue(k, v)
            val write = b.withValue(OpenTasks.SYNC1, r.etag).build()
            if (id == null) {
                writes += write
                continue
            }
            // A task already here takes Hearth's version only while it
            // has no edit of its own waiting (not dirty, not marked): the
            // check and the write are one transaction.
            val untouched = ContentProviderOperation.newAssertQuery(adapter(tasksUri))
                .withSelection("${OpenTasks.ID} = ? AND ${OpenTasks.DIRTY} = 0 AND ${OpenTasks.SYNC2} IS NULL", arrayOf(id.toString()))
                .withExpectedCount(1).build()
            try {
                provider.applyBatch(arrayListOf(untouched, write))
            } catch (e: OperationApplicationException) {
                keptBack += href
            }
        }
        apply(writes)
        val now = read(list)
        val idOfUid = now.mapNotNull { t -> (t.values[OpenTasks.UID] as String?)?.let { it to t.id } }.toMap()
        val parents = incoming.filter { (href, _) -> href !in keptBack }.mapNotNull { (href, r) ->
            val task = (r.item as? DavItem.Task)?.task ?: return@mapNotNull null
            val row = now.firstOrNull { it.href == href } ?: return@mapNotNull null
            val parent = idOfUid[task.parent]
            if (parent == row.parent) null
            else ContentProviderOperation.newUpdate(adapter(ContentUris.withAppendedId(tasksUri, row.id)))
                .withValue(OpenTasks.PARENT_ID, parent).withValue(OpenTasks.DIRTY, 0).build()
        }
        apply(parents)
        return keptBack
    }

    /** The account's task lists: Hearth's path to the row id. */
    private fun lists(): Map<String, Long> =
        provider.query(adapter(listsUri), arrayOf(OpenTasks.ID, OpenTasks.SYNC_ID), null, null, null)?.use { c ->
            buildMap { while (c.moveToNext()) c.getString(1)?.let { put(it, c.getLong(0)) } }
        } ?: emptyMap()

    /** A task row of a list. */
    private data class Row(
        val id: Long, val href: String?, val etag: String?, val marked: Boolean, val deleted: Boolean, val parent: Long?, val values: Map<String, Any?>,
    )

    private fun read(list: Long): List<Row> =
        provider.query(adapter(tasksUri), COLUMNS, "${OpenTasks.LIST_ID} = ?", arrayOf(list.toString()), null)?.use { c ->
            buildList {
                while (c.moveToNext()) {
                    val v = COLUMNS.withIndex().associate { (i, n) -> n to valueOf(c, i) }
                    add(
                        Row(
                            c.getLong(0), v[OpenTasks.SYNC_ID] as String?, v[OpenTasks.SYNC1] as String?,
                            v[OpenTasks.SYNC2] == SENDING, (v[OpenTasks.DELETED] as? Number)?.toInt() == 1,
                            (v[OpenTasks.PARENT_ID] as? Number)?.toLong(), v,
                        ),
                    )
                }
            }
        } ?: emptyList()

    private fun valueOf(c: Cursor, i: Int): Any? = when (c.getType(i)) {
        Cursor.FIELD_TYPE_INTEGER -> c.getLong(i)
        Cursor.FIELD_TYPE_NULL -> null
        else -> c.getString(i)
    }

    private fun apply(ops: List<ContentProviderOperation>) {
        for (chunk in ops.chunked(300)) provider.applyBatch(ArrayList(chunk))
    }

    /** [uri] as the sync adapter's, for this account. */
    private fun adapter(uri: Uri): Uri = uri.buildUpon()
        .appendQueryParameter(OpenTasks.CALLER_IS_SYNCADAPTER, "true")
        .appendQueryParameter(OpenTasks.ACCOUNT_NAME, account.name)
        .appendQueryParameter(OpenTasks.ACCOUNT_TYPE, account.type)
        .build()

    private companion object {
        /** A list with no colour of its own: Hearth's default calendar colour. */
        val DEFAULT_COLOR = 0xFF0082C9.toInt()

        val COLUMNS = arrayOf(
            OpenTasks.ID, OpenTasks.SYNC_ID, OpenTasks.SYNC1, OpenTasks.SYNC2, OpenTasks.DELETED, OpenTasks.PARENT_ID,
            OpenTasks.TITLE, OpenTasks.DESCRIPTION, OpenTasks.STATUS, OpenTasks.PRIORITY, OpenTasks.PERCENT_COMPLETE,
            OpenTasks.COMPLETED, OpenTasks.DTSTART, OpenTasks.DUE, OpenTasks.TZ, OpenTasks.IS_ALLDAY, OpenTasks.RRULE, OpenTasks.UID,
        )
    }
}
