package com.danvics.hearth.app

import android.content.Intent
import com.danvics.hearth.BuildConfig

/** The release build's Hearth: the built-in address, whatever started it. */
internal object LaunchOrigin {
    @Suppress("UNUSED_PARAMETER")
    fun of(intent: Intent): String = BuildConfig.HEARTH_ORIGIN
}
