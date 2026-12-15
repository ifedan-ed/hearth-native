package com.danvics.hearth.app

import android.content.Context
import android.content.Intent
import com.danvics.hearth.BuildConfig
import com.danvics.hearth.signin.ServerChoice

/** The release build's Hearth: the server typed in the Server field (the
 *  last one used), whatever started the app; none until one is typed.
 *  The updater's release key is the built-in one. */
internal object LaunchOrigin {
    /** The release build puts the system's questions (notifications). */
    const val ASKS = true

    @Suppress("UNUSED_PARAMETER")
    fun of(context: Context, intent: Intent): String? {
        keepServerOfEarlierInstall(context)
        return remembered(context)
    }

    /** Nothing to note: the launch names no Hearth. */
    @Suppress("UNUSED_PARAMETER")
    fun remember(context: Context, origin: String) = Unit

    /** The Hearth for what no launch names (workers, the documents
     *  provider, the share target): the same one. */
    fun remembered(context: Context): String? = ServerChoice.chosen(context)

    /** An app from before the Server field, signed in to the built-in
     *  Hearth (its session kept): that server is the one it uses, kept
     *  once, so an update never signs anyone out or asks for an address. */
    private fun keepServerOfEarlierInstall(context: Context) {
        if (ServerChoice.chosen(context) != null) return
        if ((context.applicationContext as HearthApplication).hasKeptSession()) {
            ServerChoice.choose(context, BuildConfig.HEARTH_ORIGIN)
        }
    }

    /** Nothing to note: the key is built in. */
    @Suppress("UNUSED_PARAMETER")
    fun rememberKey(context: Context, intent: Intent) = Unit

    /** The release key the updater trusts: the built-in one. */
    @Suppress("UNUSED_PARAMETER")
    fun releaseKey(context: Context): String = BuildConfig.HEARTH_RELEASE_KEY
}
