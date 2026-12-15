package com.danvics.hearth.accounts

import android.accounts.Account
import android.Manifest
import android.accounts.AccountManager
import android.content.ContentResolver
import android.content.Context
import android.os.Bundle
import android.util.Log
import android.provider.CalendarContract
import android.provider.ContactsContract
import com.danvics.hearth.BuildConfig
import com.danvics.hearth.R
import com.danvics.hearth.core.DavAccountInfo
import com.danvics.hearth.core.DavConfig
import java.io.File

/**
 * Hearth's system account: the one Android account of this app's type
 * (Settings, Passwords and accounts), holding the device's app password
 * for Hearth's CardDAV and CalDAV. Its two sync adapters put Hearth's
 * contacts and calendars into the system's own stores, so every contacts
 * and calendar app shows them, with no DAVx5.
 *
 * The password is an app password made for this device from the app's
 * session (the core's dav_account_create), never the person's own:
 * Remove revokes it on Hearth and takes the account off the device.
 */
object SystemAccount {
    /** The system's two stores the account always syncs. */
    private val SYSTEM = listOf(ContactsContract.AUTHORITY, CalendarContract.AUTHORITY)

    /** The stores the account syncs on this device: contacts, calendars,
     *  and tasks when OpenTasks is installed. */
    fun authorities(context: Context): List<String> =
        SYSTEM + listOfNotNull(OpenTasks.AUTHORITY.takeIf { context.packageManager.resolveContentProvider(it, 0) != null })

    /** The permissions the account's stores need on this device. */
    fun permissions(context: Context): Array<String> = buildList {
        addAll(listOf(Manifest.permission.READ_CONTACTS, Manifest.permission.WRITE_CONTACTS, Manifest.permission.READ_CALENDAR, Manifest.permission.WRITE_CALENDAR))
        if (OpenTasks.AUTHORITY in authorities(context)) addAll(listOf(OpenTasks.READ, OpenTasks.WRITE))
    }.toTypedArray()

    /** Turns syncing on for every store of [authorities]: automatic
     *  (edits upload at once) and periodic. Run when the account is added
     *  and when the app starts (OpenTasks installed since). */
    fun enable(context: Context, account: Account) {
        for (a in authorities(context)) {
            if (ContentResolver.getIsSyncable(account, a) > 0) continue
            ContentResolver.setIsSyncable(account, a, 1)
            ContentResolver.setSyncAutomatically(account, a, true)
            ContentResolver.addPeriodicSync(account, a, Bundle.EMPTY, PERIODIC_SECONDS)
        }
    }

    /** How often a sync runs on its own, in seconds. Each run asks Hearth
     *  for what changed since the last (a ctag compare when nothing did:
     *  three small requests); an edit on the device starts one at once.
     *  Push from Hearth (decision D6) will take the place of the wait. */
    const val PERIODIC_SECONDS = 60L * 60

    /** Removing the account: tries, and the wait between them while a
     *  cancelled sync lets go of it. */
    private const val REMOVE_TRIES = 5
    private const val REMOVE_WAIT_MS = 400L
    private const val TAG = "hearth.accounts"

    private const val USER_ID = "user_id"
    private const val DAV_URL = "dav_url"
    private const val APP_PASSWORD_ID = "app_password_id"
    private const val FRESH = "fresh:"
    private const val LAST = "last:"

    /** The account type (res/values/strings.xml, also in res/xml). */
    fun type(context: Context): String = context.getString(R.string.account_type)

    /** The account on this device, if added. */
    fun find(context: Context): Account? = AccountManager.get(context).getAccountsByType(type(context)).firstOrNull()

    /** The account's name as Settings shows it: `ada@hearth.example`. */
    fun nameOf(username: String, host: String) = "$username@$host"

    /**
     * Adds the account with [info]'s app password for [userId], replacing
     * one an earlier sign-in left, and turns both syncs on: automatic
     * (edits upload at once), periodic, and one now.
     */
    fun add(context: Context, userId: Long, info: DavAccountInfo, host: String): Account {
        find(context)?.let { remove(context, it) }
        val account = Account(nameOf(info.username, host), type(context))
        val data = Bundle().apply {
            putString(USER_ID, userId.toString())
            putString(DAV_URL, info.davUrl)
            putString(APP_PASSWORD_ID, info.id.toString())
            // Each store starts from nothing: what the core kept from an
            // account added before is forgotten at its first sync.
            for (a in SYSTEM + OpenTasks.AUTHORITY) putString(FRESH + a, "1")
        }
        check(AccountManager.get(context).addAccountExplicitly(account, info.password, data)) { "the account was not added" }
        enable(context, account)
        syncNow(context, account)
        return account
    }

    /** Takes the account off the device: Android removes its contacts and
     *  calendars with it (the core's sync state is forgotten when an
     *  account is added again: see [fresh]). */
    fun remove(context: Context, account: Account): Boolean {
        // A sync under way holds the account: stopped first, so the
        // removal does not race it (seen on a tablet: the removal answered
        // false while the first fill was still running).
        for (a in authorities(context)) ContentResolver.cancelSync(account, a)
        val am = AccountManager.get(context)
        repeat(REMOVE_TRIES) { i ->
            if (am.removeAccountExplicitly(account)) return true
            if (am.getAccountsByType(account.type).none { it == account }) return true
            Log.w(TAG, "the account was not removed (try ${i + 1})")
            Thread.sleep(REMOVE_WAIT_MS)
        }
        return false
    }

    /** The app password's id on Hearth (to revoke it). */
    fun appPasswordId(context: Context, account: Account): Long? =
        AccountManager.get(context).getUserData(account, APP_PASSWORD_ID)?.toLongOrNull()

    /** Whether [authority]'s store has not been filled for this account
     *  yet; [filled] marks it done. */
    fun fresh(context: Context, account: Account, authority: String): Boolean =
        AccountManager.get(context).getUserData(account, FRESH + authority) == "1"

    /** Marks [authority]'s store as filled once. */
    fun filled(context: Context, account: Account, authority: String) =
        AccountManager.get(context).setUserData(account, FRESH + authority, null)

    /** Records a sync of [authority]: when it started and ended, and
     *  whether it went through ([lastSync]). */
    fun synced(context: Context, account: Account, authority: String, started: Long, ok: Boolean) =
        AccountManager.get(context).setUserData(account, LAST + authority, "${System.currentTimeMillis()} $started ${if (ok) "ok" else "failed"}")

    /** The last sync of [authority]; null before the first. */
    fun lastSync(context: Context, account: Account, authority: String): LastSync? =
        AccountManager.get(context).getUserData(account, LAST + authority)?.split(' ')?.let { LastSync(it[0].toLong(), it[1].toLong(), it[2] == "ok") }

    /** A sync's end and start (Unix milliseconds) and whether it went through. */
    data class LastSync(val ended: Long, val started: Long, val ok: Boolean)

    /** Asks for a sync of both stores now. */
    fun syncNow(context: Context, account: Account) {
        val extras = Bundle().apply {
            putBoolean(ContentResolver.SYNC_EXTRAS_MANUAL, true)
            putBoolean(ContentResolver.SYNC_EXTRAS_EXPEDITED, true)
        }
        for (a in authorities(context)) ContentResolver.requestSync(account, a, extras)
    }

    /** Asks for a sync of both stores because Hearth said they changed
     *  (the live connection, while the app is in front): expedited, but
     *  not manual, so a store the person turned off in Android's account
     *  settings stays off. */
    fun syncChanged(context: Context, account: Account) {
        val extras = Bundle().apply { putBoolean(ContentResolver.SYNC_EXTRAS_EXPEDITED, true) }
        for (a in authorities(context)) ContentResolver.requestSync(account, a, extras)
    }

    /** Whether any store is syncing now. */
    fun syncing(context: Context, account: Account): Boolean = authorities(context).any { ContentResolver.isSyncActive(account, it) }

    /** What the core's DAV sync is made from: the account's credentials
     *  and the app's data folder (the same as the core's, so the sync's
     *  state lives in the account's store). */
    fun config(context: Context, account: Account): DavConfig {
        val am = AccountManager.get(context)
        return DavConfig(
            dataDir = File(context.noBackupFilesDir, coreFolder(context)).path,
            userId = am.getUserData(account, USER_ID).toLong(),
            davUrl = am.getUserData(account, DAV_URL),
            username = account.name.substringBeforeLast('@'),
            password = am.getPassword(account),
            platform = "android",
            build = BuildConfig.VERSION_CODE.toUInt(),
        )
    }

    /** The core's folder for the server in use (one per server). */
    private fun coreFolder(context: Context): String {
        // A synced account exists only once signed in, so a server is known.
        val origin = com.danvics.hearth.app.HearthApplication.origin(context) ?: BuildConfig.HEARTH_ORIGIN
        return com.danvics.hearth.signin.ServerAddress.folder(origin, BuildConfig.HEARTH_ORIGIN, "core")
    }
}
