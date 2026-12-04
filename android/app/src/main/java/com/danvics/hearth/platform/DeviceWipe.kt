package com.danvics.hearth.platform

import android.accounts.AccountManager
import android.content.Context
import android.util.Log
import android.webkit.CookieManager
import android.webkit.WebStorage
import androidx.work.WorkManager
import com.danvics.hearth.provider.SystemFiles
import com.danvics.hearth.shortcuts.RecentShortcuts
import java.io.File

/**
 * Hearth wiped this device (O9, 401 `device_wiped`): everything the app
 * holds for the account goes, then the app shows sign-in. The core has
 * already deleted the session, its store, the copies, offline files and
 * thumbnails (its account folders); this deletes the rest: the queued
 * background work, the system accounts the app added (contacts and
 * calendar sync), the launcher's shortcuts to the recent files, the web
 * screens' cookies and storage, the app's caches and settings, and the
 * sealed secrets with their Keystore key; and tells the system's Files
 * app that Hearth's root is gone.
 *
 * A plain 401 (`unauthorized`) is a sign-out, not a wipe: the core's own
 * deletion is enough there.
 */
object DeviceWipe {
    private const val TAG = "hearth.wipe"

    /** Deletes the app's data for the account. Safe from any thread. */
    fun run(context: Context, secrets: SealedSecretStore) {
        step("work") { WorkManager.getInstance(context).cancelAllWork() }
        step("accounts") { removeOwnAccounts(context) }
        step("shortcuts") { RecentShortcuts.clear(context) }
        step("web") {
            CookieManager.getInstance().removeAllCookies(null)
            CookieManager.getInstance().flush()
            WebStorage.getInstance().deleteAllData()
        }
        step("caches") {
            context.cacheDir.listFiles()?.forEach { it.deleteRecursively() }
            context.externalCacheDir?.listFiles()?.forEach { it.deleteRecursively() }
        }
        step("settings") { prefsFiles(context).forEach { it.delete() } }
        step("secrets") { secrets.wipe() }
        step("files app") { SystemFiles.announce(context) }
    }

    /** The system accounts of the types this app owns (its sync accounts). */
    private fun removeOwnAccounts(context: Context) {
        val am = AccountManager.get(context)
        val own = am.authenticatorTypes.filter { it.packageName == context.packageName }.map { it.type }.toSet()
        for (a in am.accounts.filter { it.type in own }) am.removeAccountExplicitly(a)
    }

    /** The app's SharedPreferences files (Home's dismissed card and the like). */
    private fun prefsFiles(context: Context): List<File> =
        File(context.applicationInfo.dataDir, "shared_prefs").listFiles()?.toList().orEmpty()

    /** One part of the wipe; a part that fails does not stop the others. */
    private inline fun step(name: String, block: () -> Unit) {
        try {
            block()
        } catch (e: Exception) {
            Log.w(TAG, name, e)
        }
    }
}
