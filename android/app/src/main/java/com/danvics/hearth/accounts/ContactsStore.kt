package com.danvics.hearth.accounts

import android.accounts.Account
import android.content.ContentProviderClient
import android.content.ContentProviderOperation
import android.content.ContentUris
import android.content.ContentValues
import android.content.OperationApplicationException
import android.net.Uri
import android.provider.ContactsContract
import android.provider.ContactsContract.CommonDataKinds.Photo
import android.provider.ContactsContract.Data
import android.provider.ContactsContract.RawContacts
import com.danvics.hearth.core.DavCollection
import com.danvics.hearth.core.DavContact
import com.danvics.hearth.core.DavItem
import com.danvics.hearth.core.DavLocalChange
import com.danvics.hearth.core.DavOutcome
import com.danvics.hearth.core.DavSyncInterface
import com.danvics.hearth.core.DavWant

/**
 * Hearth's address books in Android's contacts provider, under the
 * system account. Every address book's contacts are raw contacts of the
 * one account; each remembers its resource (SOURCE_ID), the ETag it was
 * written from (SYNC1) and its address book (SYNC2). A contact made on
 * the device goes to the first address book one may write to; SYNC4
 * keeps the UID it is given before it is first sent. SYNC3 is the mark
 * of a change being sent ([SENDING]).
 *
 * The photo is a Data row this store marks (Data.SYNC1) when it writes
 * one: a marked row the provider still has at version 0 is the photo
 * Hearth sent, so its bytes (which the provider scales) are never sent
 * back as an edit; any other photo row is the person's new photo.
 */
class ContactsStore(private val provider: ContentProviderClient, private val account: Account) : DavStore {
    override val want = DavWant.CONTACTS

    override fun accepts(c: DavCollection) = c.addressBook

    // The account's contacts need no collection rows of their own.
    override fun prepare(cols: List<DavCollection>) {
        // Contacts of an address book gone from Hearth go with it.
        val hrefs = cols.map { it.href }
        val gone = query(RawContacts.CONTENT_URI, arrayOf(RawContacts._ID, RawContacts.SYNC2), null, null) { c ->
            c.getLong(0) to c.getString(1)
        }.filter { (_, book) -> book != null && book !in hrefs }
        apply(gone.map { (id, _) -> ContentProviderOperation.newDelete(adapter(ContentUris.withAppendedId(RawContacts.CONTENT_URI, id))).build() })
    }

    override fun changes(col: DavCollection, cols: List<DavCollection>, sync: DavSyncInterface): List<DavLocalChange> {
        // New contacts (no address book yet) belong to the first writable one.
        val home = cols.firstOrNull { it.writable }?.href
        // Every dirty row is marked as being sent and made clean before
        // any is read: an edit from here on makes its row dirty again.
        provider.update(
            adapter(RawContacts.CONTENT_URI),
            ContentValues().apply { put(RawContacts.DIRTY, 0); put(RawContacts.SYNC3, SENDING) },
            "${RawContacts.ACCOUNT_TYPE} = ? AND ${RawContacts.ACCOUNT_NAME} = ? AND ${RawContacts.DIRTY} = 1 AND ${RawContacts.DELETED} = 0",
            arrayOf(account.type, account.name),
        )
        val rows = query(
            RawContacts.CONTENT_URI,
            arrayOf(RawContacts._ID, RawContacts.SOURCE_ID, RawContacts.SYNC1, RawContacts.SYNC2, RawContacts.DELETED, RawContacts.SYNC4),
            "(${RawContacts.SYNC3} = ? OR ${RawContacts.DELETED} = 1)", arrayOf(SENDING),
        ) { c -> Changed(c.getLong(0), c.getString(1), c.getString(2), c.getString(3), c.getInt(4) == 1, c.getString(5)) }
        return rows.filter { it.book == col.href || (it.book == null && col.href == home) }.map { r ->
            if (r.deleted) return@map DavLocalChange(r.id, r.href, r.etag, null)
            val base = r.href?.let { (sync.base(it, want) as? DavItem.Contact)?.contact }
            val contact = ContactRows.contactOf(dataRows(r.id), base, photo(r.id, base))
            // A contact not yet on Hearth goes under the UID kept in its
            // row, given once and before it is sent.
            val named = if (r.href == null) contact.copy(uid = r.uid ?: newUid().also { keepUid(r.id, it) }) else contact
            DavLocalChange(r.id, r.href, r.etag, DavItem.Contact(named))
        }
    }

    private fun keepUid(id: Long, uid: String) {
        provider.update(
            adapter(ContentUris.withAppendedId(RawContacts.CONTENT_URI, id)),
            ContentValues().apply { put(RawContacts.SYNC4, uid) }, null, null,
        )
    }

    /** Passes only while raw contact [id] has no edit Hearth has not got:
     *  not dirty and not marked. First in a batch, it fails the whole
     *  batch otherwise. */
    private fun untouched(id: Long): ContentProviderOperation =
        ContentProviderOperation.newAssertQuery(adapter(RawContacts.CONTENT_URI))
            .withSelection(
                "${RawContacts._ID} = ? AND ${RawContacts.DIRTY} = 0 AND ${RawContacts.SYNC3} IS NULL",
                arrayOf(id.toString()),
            ).withExpectedCount(1).build()

    /** Applies [ops] to raw contact [id] only if it is [untouched], in
     *  one transaction; whether it was. */
    private fun applyIfUntouched(id: Long, ops: List<ContentProviderOperation>): Boolean = try {
        provider.applyBatch(ArrayList(listOf(untouched(id)) + ops))
        true
    } catch (e: OperationApplicationException) {
        false
    }

    override fun apply(col: DavCollection, outcome: DavOutcome): List<String> {
        val keptBack = ArrayList<String>()
        val ops = ArrayList<ContentProviderOperation>()
        for (u in outcome.uploaded) {
            // Hearth has what was sent: the mark goes. The dirty flag is
            // left alone: set, it is an edit made since.
            ops += ContentProviderOperation.newUpdate(adapter(ContentUris.withAppendedId(RawContacts.CONTENT_URI, u.localId)))
                .withValue(RawContacts.SOURCE_ID, u.href).withValue(RawContacts.SYNC1, u.etag).withValue(RawContacts.SYNC2, col.href)
                .withValue(RawContacts.SYNC3, null).build()
        }
        for (id in outcome.deleted + outcome.dropped) {
            ops += ContentProviderOperation.newDelete(adapter(ContentUris.withAppendedId(RawContacts.CONTENT_URI, id))).build()
        }
        for (href in outcome.removed) {
            // Removed on Hearth; a row with an edit of its own stays, and
            // the next sync makes it on Hearth again.
            ops += ContentProviderOperation.newDelete(adapter(RawContacts.CONTENT_URI))
                .withSelection(
                    "${RawContacts.ACCOUNT_TYPE} = ? AND ${RawContacts.ACCOUNT_NAME} = ? AND ${RawContacts.SOURCE_ID} = ?" +
                        " AND ${RawContacts.DIRTY} = 0 AND ${RawContacts.SYNC3} IS NULL",
                    arrayOf(account.type, account.name, href),
                ).build()
        }
        apply(ops)
        // An edit merged with Hearth's change: the row takes the merged
        // contact unless it was edited again meanwhile.
        for (u in outcome.uploaded) {
            val merged = (u.item as? DavItem.Contact)?.contact?.takeIf { u.merged } ?: continue
            if (!applyIfUntouched(u.localId, rewrite(u.localId, merged, u.etag))) keptBack += u.href
        }
        // Changed on Hearth: a batch per contact (a new one's rows refer
        // back to its raw contact's insert).
        val known = query(RawContacts.CONTENT_URI, arrayOf(RawContacts._ID, RawContacts.SOURCE_ID), "${RawContacts.SOURCE_ID} IS NOT NULL", null) { c ->
            c.getString(1) to c.getLong(0)
        }.toMap()
        val batch = ArrayList<ContentProviderOperation>()
        for (r in outcome.changed) {
            val contact = (r.item as? DavItem.Contact)?.contact ?: continue
            val id = known[r.href]
            if (id != null) {
                // Hearth's version goes over the row only while the row
                // has no edit of its own waiting.
                val update = ContentProviderOperation.newUpdate(adapter(ContentUris.withAppendedId(RawContacts.CONTENT_URI, id)))
                    .withValue(RawContacts.SYNC1, r.etag).withValue(RawContacts.SYNC2, col.href).build()
                if (!applyIfUntouched(id, listOf(update) + rewrite(id, contact, r.etag))) keptBack += r.href
            } else {
                val at = batch.size
                batch += ContentProviderOperation.newInsert(adapter(RawContacts.CONTENT_URI))
                    .withValue(RawContacts.ACCOUNT_NAME, account.name).withValue(RawContacts.ACCOUNT_TYPE, account.type)
                    .withValue(RawContacts.SOURCE_ID, r.href).withValue(RawContacts.SYNC1, r.etag).withValue(RawContacts.SYNC2, col.href)
                    .build()
                batch += inserts(contact, r.etag) { it.withValueBackReference(Data.RAW_CONTACT_ID, at) }
            }
            // A batch holds a few hundred operations at most.
            if (batch.size > BATCH) {
                apply(batch)
                batch.clear()
            }
        }
        apply(batch)
        return keptBack
    }

    /** Replaces the rows of raw contact [id] with [c]'s. */
    private fun rewrite(id: Long, c: DavContact, etag: String): List<ContentProviderOperation> {
        val mimes = ContactRows.MIMES + Photo.CONTENT_ITEM_TYPE
        val delete = ContentProviderOperation.newDelete(adapter(Data.CONTENT_URI))
            .withSelection("${Data.RAW_CONTACT_ID} = ? AND ${Data.MIMETYPE} IN (${mimes.joinToString(",") { "?" }})", arrayOf(id.toString()) + mimes)
            .build()
        return listOf(delete) + inserts(c, etag) { it.withValue(Data.RAW_CONTACT_ID, id) }
    }

    /** The insert operations of [c]'s rows, tied to their raw contact by [owner]. */
    private fun inserts(c: DavContact, etag: String, owner: (ContentProviderOperation.Builder) -> ContentProviderOperation.Builder): List<ContentProviderOperation> {
        val out = ContactRows.rowsOf(c).map { row ->
            val b = owner(ContentProviderOperation.newInsert(adapter(Data.CONTENT_URI))).withValue(Data.MIMETYPE, row.mime)
            for ((k, v) in row.values) b.withValue(k, v)
            if (row.primary) b.withValue(Data.IS_PRIMARY, 1)
            b.build()
        }
        if (c.photo.isEmpty()) return out
        return out + owner(ContentProviderOperation.newInsert(adapter(Data.CONTENT_URI)))
            .withValue(Data.MIMETYPE, Photo.CONTENT_ITEM_TYPE).withValue(Photo.PHOTO, c.photo)
            .withValue(Data.SYNC1, PHOTO_MARK + etag).build()
    }

    /** The rows of raw contact [id] this store maps. */
    private fun dataRows(id: Long): List<DataRow> {
        val cols = ContactRows.COLUMNS.values.flatten().distinct()
        return query(Data.CONTENT_URI, arrayOf(Data.MIMETYPE, Data.IS_PRIMARY) + cols, "${Data.RAW_CONTACT_ID} = ?", arrayOf(id.toString())) { c ->
            val mime = c.getString(0)
            val wanted = ContactRows.COLUMNS[mime] ?: return@query null
            DataRow(mime, wanted.associateWith { c.getString(c.getColumnIndexOrThrow(it)) }, c.getInt(1) == 1)
        }.filterNotNull()
    }

    /**
     * The photo now on the device: Hearth's own (the base's bytes) when the
     * marked row is untouched, else the person's, read whole from the
     * provider's photo store (the row's own bytes are only a thumbnail).
     */
    private fun photo(id: Long, base: DavContact?): ByteArray {
        val row = query(Data.CONTENT_URI, arrayOf(Data._ID, Data.SYNC1, Data.DATA_VERSION, Photo.PHOTO), "${Data.RAW_CONTACT_ID} = ? AND ${Data.MIMETYPE} = ?", arrayOf(id.toString(), Photo.CONTENT_ITEM_TYPE)) { c ->
            Triple(c.getString(1), c.getInt(2), c.getBlob(3))
        }.firstOrNull() ?: return ByteArray(0)
        val (mark, version, thumb) = row
        if (mark?.startsWith(PHOTO_MARK) == true && version == 0 && base != null) return base.photo
        val full = ContactsContract.RawContacts.CONTENT_URI.buildUpon().appendPath(id.toString())
            .appendPath(RawContacts.DisplayPhoto.CONTENT_DIRECTORY).build()
        return runCatching { provider.openAssetFile(full, "r")?.createInputStream()?.use { it.readBytes() } }.getOrNull()
            ?: thumb ?: ByteArray(0)
    }

    /** The account's rows of [uri] matching [where], read by [read]. */
    private fun <T> query(uri: Uri, cols: Array<String>, where: String?, args: Array<String>?, read: (android.database.Cursor) -> T): List<T> {
        val sel = "${RawContacts.ACCOUNT_TYPE} = ? AND ${RawContacts.ACCOUNT_NAME} = ?" + (where?.let { " AND ($it)" } ?: "")
        val a = arrayOf(account.type, account.name) + (args ?: emptyArray())
        return provider.query(adapter(uri), cols, sel, a, null)?.use { c ->
            buildList { while (c.moveToNext()) add(read(c)) }
        } ?: emptyList()
    }

    private fun apply(ops: List<ContentProviderOperation>) {
        if (ops.isNotEmpty()) provider.applyBatch(ArrayList(ops))
    }

    /** [uri] as the sync adapter's: no DIRTY marks, real deletes. */
    private fun adapter(uri: Uri): Uri = uri.buildUpon()
        .appendQueryParameter(ContactsContract.CALLER_IS_SYNCADAPTER, "true")
        .appendQueryParameter(RawContacts.ACCOUNT_NAME, account.name)
        .appendQueryParameter(RawContacts.ACCOUNT_TYPE, account.type)
        .build()

    /** A raw contact changed on the device. */
    private data class Changed(val id: Long, val href: String?, val etag: String?, val book: String?, val deleted: Boolean, val uid: String?)

    private companion object {
        /** Operations per batch before it is sent. */
        const val BATCH = 300

        /** Data.SYNC1 of a photo row this store wrote. */
        const val PHOTO_MARK = "hearth:"
    }
}
