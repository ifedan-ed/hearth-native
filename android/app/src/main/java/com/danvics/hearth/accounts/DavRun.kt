package com.danvics.hearth.accounts

import android.accounts.Account
import android.content.Context
import android.content.SyncResult
import android.util.Log
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.DavCollection
import com.danvics.hearth.core.DavLocalChange
import com.danvics.hearth.core.DavOutcome
import com.danvics.hearth.core.DavSync
import com.danvics.hearth.core.DavSyncInterface
import com.danvics.hearth.core.DavWant
import kotlinx.coroutines.runBlocking

/**
 * One of the system's stores (the contacts provider, the calendar
 * provider) as the sync sees it: which of Hearth's collections it holds,
 * its own changes, and how it takes an outcome. The two-way logic is the
 * core's (hearth-core-dav); a store only reads and writes rows.
 */
interface DavStore {
    /** What the core reads Hearth's resources as. */
    val want: DavWant

    /** Whether this store shows [c]. */
    fun accepts(c: DavCollection): Boolean

    /** Makes, updates and removes the store's own collections (calendars)
     *  to match [cols]. */
    fun prepare(cols: List<DavCollection>)

    /**
     * The rows changed on the device in [col], as the core takes them.
     *
     * A row is marked as being sent and made clean before it is read
     * (see [SENDING]): an edit made while the sync runs makes it dirty
     * again, and so is sent by the next sync whatever this one does. A
     * new row is given its UID here, before it is sent, so a write whose
     * answer is lost is found again under the same name.
     */
    fun changes(col: DavCollection, cols: List<DavCollection>, sync: DavSyncInterface): List<DavLocalChange>

    /**
     * Stores what the sync of [col] did. A row edited on the device
     * since [changes] read it is never overwritten or removed here: the
     * resources whose version from Hearth (or a merged one) could not be
     * stored for that reason are answered, for [DavSyncInterface.confirm]
     * to keep back, and the next sync merges the edit with them.
     */
    fun apply(col: DavCollection, outcome: DavOutcome): List<String>
}

/**
 * The mark of a row whose change is being sent, in a sync column of its
 * own (RawContacts.SYNC3, Events.SYNC_DATA2, a task's sync2). The row's
 * dirty flag is cleared when the mark is set and never by an outcome, so
 * only an edit sets it again; a marked row is sent until an outcome says
 * Hearth has it (a failed or killed sync leaves the mark).
 */
const val SENDING = "sending"

/** A UID for a row made on the device (RFC 4122, version 4). */
fun newUid(): String = java.util.UUID.randomUUID().toString()

/**
 * One sync of [store] for [account], as a sync adapter runs it: every
 * collection both ways, each confirmed to the core only once the store
 * has taken it (a sync cut short is run again whole next time). Errors
 * go into [result], which tells Android when to try again: Hearth not
 * reachable is an IO error (soon), a refused app password an auth error
 * (Settings then shows the account's problem).
 */
fun runSync(context: Context, account: Account, authority: String, store: DavStore, result: SyncResult) {
    val started = System.currentTimeMillis()
    var cancelled = false
    try {
        DavSync(SystemAccount.config(context, account)).use { sync -> runBlocking {
            val cols = sync.collections().filter(store::accepts)
            if (SystemAccount.fresh(context, account, authority)) cols.forEach { sync.forgetCollection(it.href, store.want) }
            store.prepare(cols)
            for (col in cols) {
                val local = store.changes(col, cols, sync)
                val out = sync.sync(col, store.want, local)
                val keptBack = store.apply(col, out)
                sync.confirm(out.id, keptBack)
                result.stats.numInserts += out.changed.size.toLong()
                result.stats.numDeletes += (out.removed.size + out.deleted.size).toLong()
                result.stats.numUpdates += out.uploaded.size.toLong()
                // Hearth went out of reach midway: what was done is
                // stored, and Android is told to run the sync again soon.
                if (out.incomplete) {
                    result.stats.numIoExceptions++
                    return@runBlocking
                }
            }
            SystemAccount.filled(context, account, authority)
            Log.i(TAG, "$authority: ${cols.size} collections, ${result.stats.numInserts} in, ${result.stats.numUpdates} up, ${result.stats.numDeletes} gone, ${System.currentTimeMillis() - started} ms")
        } }
    } catch (e: InterruptedException) {
        // Android cancelled the sync (the account removed, the sync turned
        // off): what was confirmed stays, the rest runs again next time.
        Log.i(TAG, "$authority: cancelled")
        cancelled = true
    } catch (e: CoreException.Offline) {
        result.stats.numIoExceptions++
    } catch (e: CoreException.SignedOut) {
        Log.w(TAG, "the app password was refused", e)
        result.stats.numAuthExceptions++
    } catch (e: CoreException) {
        Log.w(TAG, "sync of $authority", e)
        result.stats.numIoExceptions++
    } catch (e: android.content.OperationApplicationException) {
        Log.w(TAG, "the store of $authority", e)
        result.databaseError = true
    } catch (e: android.os.RemoteException) {
        Log.w(TAG, "the store of $authority", e)
        result.databaseError = true
    } catch (e: RuntimeException) {
        // The provider is another process: what it throws back (a bug of
        // its own, a row it refuses) fails this sync, never the app.
        Log.e(TAG, "the store of $authority refused", e)
        result.databaseError = true
    } finally {
        // A cancelled run is no sync: the last one stays the last.
        if (!cancelled) SystemAccount.synced(context, account, authority, started, !result.hasError())
    }
}

private const val TAG = "hearth.dav"
