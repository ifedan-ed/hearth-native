package com.danvics.hearth.app

import android.content.Context
import android.content.Intent

/**
 * The test builds' Hearth (debug and benchmark only; the release build has
 * its own LaunchOrigin with no extra): the launch intent's `hearth.origin`
 * when the test runner names one (the stand-in server, through adb
 * reverse), else the server typed in the Server field. The last one named is remembered,
 * so the workers, the documents provider and the share target, which no
 * launch names, talk to the same Hearth, and do nothing before a launch.
 */
internal object LaunchOrigin {
    /** The test builds put none of the system's questions (notifications):
     *  the dialog would stand over the flows' screens. */
    const val ASKS = false

    /** The launch intent's extra naming another Hearth. */
    const val EXTRA = "hearth.origin"
    private const val PREFS = "hearth-test-origin"

    fun of(context: Context, intent: Intent): String? =
        intent.getStringExtra(EXTRA) ?: com.danvics.hearth.signin.ServerChoice.chosen(context)

    /** Notes the Hearth a launch named (tests). */
    fun remember(context: Context, origin: String) {
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putString("origin", origin).commit()
    }

    /** None until a launch named one: a test build's workers and provider
     *  wait for the app to be started (the system asks the provider for
     *  its roots as soon as it is installed). */
    fun remembered(context: Context): String? =
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString("origin", null)
}
