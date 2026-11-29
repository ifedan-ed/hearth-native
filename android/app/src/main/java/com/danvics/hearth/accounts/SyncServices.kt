package com.danvics.hearth.accounts

import android.accounts.Account
import android.app.Service
import android.content.AbstractThreadedSyncAdapter
import android.content.ContentProviderClient
import android.content.Context
import android.content.Intent
import android.content.SyncResult
import android.os.Bundle
import android.os.IBinder

/**
 * A sync adapter over one of the system's stores: Android calls it on its
 * own thread when a sync is due (periodic, an edit on the device, Sync
 * now), and [runSync] does the work with the store [storeOf] makes.
 */
private class DavAdapter(
    context: Context,
    private val storeOf: (ContentProviderClient, Account) -> DavStore,
) : AbstractThreadedSyncAdapter(context, true, false) {
    override fun onPerformSync(account: Account, extras: Bundle, authority: String, provider: ContentProviderClient, result: SyncResult) {
        runSync(context, account, authority, storeOf(provider, account), result)
    }
}

/** The contacts sync adapter's service (res/xml/sync_contacts.xml). */
class ContactsSyncService : Service() {
    private val adapter by lazy { DavAdapter(applicationContext) { p, a -> ContactsStore(p, a) } }

    override fun onBind(intent: Intent): IBinder = adapter.syncAdapterBinder
}

/** The calendar sync adapter's service (res/xml/sync_calendar.xml). */
class CalendarSyncService : Service() {
    private val adapter by lazy { DavAdapter(applicationContext) { p, a -> CalendarStore(p, a) } }

    override fun onBind(intent: Intent): IBinder = adapter.syncAdapterBinder
}

/** The tasks sync adapter's service (res/xml/sync_tasks.xml), for
 *  OpenTasks' provider. */
class TasksSyncService : Service() {
    private val adapter by lazy { DavAdapter(applicationContext) { p, a -> TasksStore(p, a) } }

    override fun onBind(intent: Intent): IBinder = adapter.syncAdapterBinder
}
