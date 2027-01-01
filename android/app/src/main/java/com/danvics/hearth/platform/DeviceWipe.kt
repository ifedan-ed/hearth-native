package com.danvics.hearth.platform

import android.accounts.AccountManager
import android.content.Context
import android.util.Log
import androidx.work.WorkManager
import com.danvics.hearth.provider.SystemFiles
import com.danvics.hearth.shortcuts.RecentShortcuts
import com.danvics.hearth.transfers.TransferJobService
import com.danvics.hearth.transfers.TransferWorker

/**
 * Hearth wiped this device (O9, 401 `device_wiped`): everything the app
 * holds for the account goes, then the app shows sign-in. The core has
 * already deleted the session, its store, the copies, offline files and
 * thumbnails (its account folders); this deletes the rest: the queued
 * background work, the system accounts the app added (contacts and
 * calendar sync), the launcher's shortcuts to the recent files, the web
 * screens' cookies and storage, the app's caches and settings, and the
 * sealed secrets with their Keystore key (AppData, shared with Hearth
 * Talk); and tells the system's Files app that Hearth's root is gone.
 *
 * A plain 401 (`unauthorized`) is a sign-out, not a wipe: the settings
 * and the secrets' key stay (HearthRoot's signed-out step clears the web
 * session and the caches).
 */
object DeviceWipe {
    private const val TAG = "hearth.wipe"

    /** Deletes the app's data for the account. Safe from any thread. */
    fun run(context: Context, secrets: SealedSecretStore) {
        step("work") { WorkManager.getInstance(context).cancelAllWork() }
        if (TransferWorker.JOBS) step("transfers") { TransferJobService.cancel(context) }
        step("accounts") { removeOwnAccounts(context) }
        step("shortcuts") { RecentShortcuts.clear(context, wiped = true) }
        step("the person's") { SessionEnd.run(context) }
        AppData.webSession()
        AppData.wiped(context, secrets)
        step("files app") { SystemFiles.announce(context) }
    }

    /** The system accounts of the types this app owns (its sync accounts). */
    private fun removeOwnAccounts(context: Context) {
        val am = AccountManager.get(context)
        val own = am.authenticatorTypes.filter { it.packageName == context.packageName }.map { it.type }.toSet()
        for (a in am.accounts.filter { it.type in own }) am.removeAccountExplicitly(a)
    }

    /** One part of the wipe; a part that fails does not stop the others. */
    private inline fun step(name: String, block: () -> Unit) {
        try {
            block()
        } catch (e: Exception) {
            Log.w(TAG, name, e)
        }
    }
}
