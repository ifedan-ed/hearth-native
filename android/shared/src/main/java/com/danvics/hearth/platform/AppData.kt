package com.danvics.hearth.platform

import android.content.Context
import android.util.Log
import android.webkit.CookieManager
import android.webkit.WebStorage
import java.io.File

/**
 * What the apps hold for an account outside the core's folder, and its
 * removal when the session ends. The core deletes its own (the session,
 * the store, copies, Talk's keys); the apps call here for the rest, one
 * place for Hearth and Hearth Talk:
 *
 * - every sign-out, by the person or by Hearth: the web screens' session
 *   and stored data ([webSession], Hearth alone has web screens) and the
 *   app's caches ([caches]: the web views' HTTP cache, photos taken for an
 *   upload or a chat, voice notes and files staged for sending). The
 *   caches go once for each session that ends ([sessionBegan],
 *   [sessionEnded]), in whichever process and at whichever start the app
 *   first shows signed out: never again while it waits signed out, when
 *   what is in the cache is the next person's (a file shared to the app
 *   before signing in);
 * - a remote wipe ([wiped]): those, then the settings and the sealed
 *   secrets with their Keystore key.
 *
 * Safe from any thread. A part that fails does not stop the others.
 */
object AppData {
    private const val TAG = "hearth.data"

    /** The web screens' cookies and everything their pages stored (the
     *  JavaScript storage APIs' data). */
    fun webSession() {
        step("cookies") {
            CookieManager.getInstance().removeAllCookies(null)
            CookieManager.getInstance().flush()
        }
        step("web storage") { WebStorage.getInstance().deleteAllData() }
    }

    /** Everything in the app's cache folders (internal and external). */
    fun caches(context: Context) {
        step("caches") {
            context.cacheDir.listFiles()?.forEach { it.deleteRecursively() }
            context.externalCacheDir?.listFiles()?.forEach { it.deleteRecursively() }
        }
    }

    /** A session is here: its end will clear the caches. Cheap enough to
     *  call at every start signed in. */
    fun sessionBegan(context: Context) {
        step("session mark") { mark(context).createNewFile() }
    }

    /** The app is signed out: the caches of the session that ended go,
     *  once. With no session since the last time, nothing is touched. */
    fun sessionEnded(context: Context) {
        if (mark(context).delete()) caches(context)
    }

    /** The mark of a session seen, in the app's own files (never in a
     *  backup, never in the caches it stands for). */
    private fun mark(context: Context): File = File(context.noBackupFilesDir, "session-seen")

    /** A wiped device: the caches, the app's settings, and the sealed
     *  secrets with their key. (The caller clears the web session too
     *  where the app has one.) */
    fun wiped(context: Context, secrets: SealedSecretStore) {
        caches(context)
        step("settings") {
            File(context.applicationInfo.dataDir, "shared_prefs").listFiles()?.filter { it.name.endsWith(".xml") }?.forEach {
                val name = it.name.removeSuffix(".xml")
                // Emptied first: Android keeps a file's values in memory
                // and writes them all back at the next change.
                context.getSharedPreferences(name, Context.MODE_PRIVATE).edit().clear().commit()
                context.deleteSharedPreferences(name)
            }
        }
        step("secrets") { secrets.wipe() }
    }

    /** One part; a failure is logged by its name only. */
    private inline fun step(name: String, block: () -> Unit) {
        try {
            block()
        } catch (e: Exception) {
            Log.w(TAG, "$name: ${e.javaClass.simpleName}")
        }
    }
}
