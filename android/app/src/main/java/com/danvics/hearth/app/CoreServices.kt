package com.danvics.hearth.app

import android.util.Log
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.UpdaterInterface
import com.danvics.hearth.platform.CoreEvents

/** The process's core, what it reports, and the Hearth it talks to.
 *  [makeUpdater] makes the in-app updater for a release key. */
class CoreServices(
    val hearth: HearthInterface,
    val events: CoreEvents,
    val origin: String,
    private val makeUpdater: (String) -> UpdaterInterface,
) {
    private var updater: UpdaterInterface? = null

    /** The process's one updater (it remembers when it last asked Hearth,
     *  so a day's checks are one), trusting [releaseKey]. */
    @Synchronized
    fun updater(releaseKey: String): UpdaterInterface = updater ?: makeUpdater(releaseKey).also { updater = it }

    /**
     * Whether an account is signed in, opening the kept one from the device
     * when no screen has yet (a worker, the documents provider or the share
     * target can start the process with no activity).
     */
    fun signedIn(): Boolean = try {
        hearth.account() != null || hearth.restoreKept() != null
    } catch (e: CoreException) {
        Log.w("hearth.core", "restoreKept", e)
        false
    }
}
