package com.danvics.hearth.app

import android.util.Log
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.UpdaterInterface
import com.danvics.hearth.platform.CoreEvents
import com.danvics.hearth.platform.NotesEvents

/** The process's core, what it reports (Notes' changes in [notes]), and
 *  the Hearth it talks to.
 *  [updater] makes an in-app updater trusting a release key: one per start
 *  of the app's screen (its model's), which asks Hearth at that start and
 *  then at most once a day. */
class CoreServices(
    val hearth: HearthInterface,
    val events: CoreEvents,
    val origin: String,
    val updater: (releaseKey: String) -> UpdaterInterface,
    val notes: NotesEvents = NotesEvents(),
) {
    init {
        // The core takes one Notes observer: this process's, from the start.
        hearth.notesObserve(notes)
    }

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
