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
 *   upload or a chat, voice notes and files staged for sending);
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

    /** A wiped device: the caches, the app's settings, and the sealed
     *  secrets with their key. (The caller clears the web session too
     *  where the app has one.) */
    fun wiped(context: Context, secrets: SealedSecretStore) {
        caches(context)
        step("settings") { File(context.applicationInfo.dataDir, "shared_prefs").listFiles()?.forEach { it.delete() } }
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
