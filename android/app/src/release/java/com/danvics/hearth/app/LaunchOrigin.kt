package com.danvics.hearth.app

import android.content.Context
import android.content.Intent
import com.danvics.hearth.BuildConfig
import com.danvics.hearth.signin.ServerChoice

/** The release build's Hearth: the server chosen at sign-in (the Server
 *  field), else the built-in address, whatever started the app. */
internal object LaunchOrigin {
    @Suppress("UNUSED_PARAMETER")
    fun of(context: Context, intent: Intent): String = remembered(context)

    /** Nothing to note: the launch names no Hearth. */
    @Suppress("UNUSED_PARAMETER")
    fun remember(context: Context, origin: String) = Unit

    /** The Hearth for what no launch names (workers, the documents
     *  provider, the share target): the same one. */
    fun remembered(context: Context): String? = ServerChoice.chosen(context) ?: BuildConfig.HEARTH_ORIGIN
}
