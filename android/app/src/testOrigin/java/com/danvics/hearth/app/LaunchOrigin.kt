package com.danvics.hearth.app

import android.content.Context
import android.content.Intent
import com.danvics.hearth.BuildConfig

/**
 * The test builds' Hearth (debug and benchmark only; the release build has
 * its own LaunchOrigin with no extra): the launch intent's `hearth.origin`
 * when the test runner names one (the stand-in server, through adb
 * reverse), else the server typed in the Server field. The last one named is remembered,
 * so the workers, the documents provider and the share target, which no
 * launch names, talk to the same Hearth, and do nothing before a launch.
 * The updater's release key is taken the same way (`hearth.releaseKey`:
 * the stand-in's test key), else the built-in one.
 */
internal object LaunchOrigin {
    /** The test builds put none of the system's questions (notifications):
     *  the dialog would stand over the flows' screens. */
    const val ASKS = false

    /** The launch intent's extra naming another Hearth. */
    const val EXTRA = "hearth.origin"
    /** The launch intent's extra naming another release key. */
    const val KEY_EXTRA = "hearth.releaseKey"
    private const val PREFS = "hearth-test-origin"

    fun of(context: Context, intent: Intent): String? =
        intent.getStringExtra(EXTRA) ?: com.danvics.hearth.signin.ServerChoice.chosen(context)

    /** Notes the Hearth a launch named (tests). */
    fun remember(context: Context, origin: String) {
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putString("origin", origin).commit()
    }

    /** Notes the release key a launch named, or the built-in one when it
     *  named none (a test's key never outlives the launch that gave it). */
    fun rememberKey(context: Context, intent: Intent) {
        val key = intent.getStringExtra(KEY_EXTRA) ?: BuildConfig.HEARTH_RELEASE_KEY
        val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        // Written only when it changes: a disk write on every start would
        // cost the cold start (measured on this build).
        if (prefs.getString("release-key", null) != key) prefs.edit().putString("release-key", key).commit()
    }

    /** The release key the updater trusts. */
    fun releaseKey(context: Context): String =
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString("release-key", null) ?: BuildConfig.HEARTH_RELEASE_KEY

    /** None until a launch named one: a test build's workers and provider
     *  wait for the app to be started (the system asks the provider for
     *  its roots as soon as it is installed). */
    fun remembered(context: Context): String? =
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString("origin", null)
}
