package com.danvics.hearth.app

import android.content.Context
import android.content.Intent
import com.danvics.hearth.BuildConfig

/** The release build's Hearth: the built-in address, whatever started it. */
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
}
