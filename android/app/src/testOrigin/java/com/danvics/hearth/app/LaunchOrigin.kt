package com.danvics.hearth.app

import android.content.Intent
import com.danvics.hearth.BuildConfig

/**
 * The test builds' Hearth (debug and benchmark only; the release build has
 * its own LaunchOrigin with no extra): the launch intent's `hearth.origin`
 * when the test runner names one (the stand-in server, through adb
 * reverse), else the built-in address.
 */
internal object LaunchOrigin {
    /** The launch intent's extra naming another Hearth. */
    const val EXTRA = "hearth.origin"

    fun of(intent: Intent): String = intent.getStringExtra(EXTRA) ?: BuildConfig.HEARTH_ORIGIN
}
