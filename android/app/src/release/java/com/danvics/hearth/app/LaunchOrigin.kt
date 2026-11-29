package com.danvics.hearth.app

import android.content.Context
import android.content.Intent
import com.danvics.hearth.BuildConfig

/** The release build's Hearth: the built-in address and release key,
 *  whatever started it. */
internal object LaunchOrigin {
    @Suppress("UNUSED_PARAMETER")
    fun of(intent: Intent): String = BuildConfig.HEARTH_ORIGIN

    /** Nothing to note: there is one Hearth. */
    @Suppress("UNUSED_PARAMETER")
    fun remember(context: Context, origin: String) = Unit

    /** The Hearth for what no launch names (workers, the documents
     *  provider, the share target). */
    @Suppress("UNUSED_PARAMETER")
    fun remembered(context: Context): String? = BuildConfig.HEARTH_ORIGIN

    /** Nothing to note: the key is built in. */
    @Suppress("UNUSED_PARAMETER")
    fun rememberKey(context: Context, intent: Intent) = Unit

    /** The release key the updater trusts: the built-in one. */
    @Suppress("UNUSED_PARAMETER")
    fun releaseKey(context: Context): String = BuildConfig.HEARTH_RELEASE_KEY
}
