package com.danvics.hearth.app

import android.util.Log
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.UpdaterInterface
import com.danvics.hearth.platform.BellEvents
import com.danvics.hearth.platform.CoreEvents
import com.danvics.hearth.platform.NotesEvents
import com.danvics.hearth.platform.TasksEvents

/** The process's core, what it reports (Notes' changes in [notes],
 *  Tasks' in [tasks], the bell's in [bell]), and
 *  the Hearth it talks to.
 *  [updater] makes an in-app updater trusting a release key: one per start
 *  of the app's screen (its model's), which asks Hearth at that start and
 *  then once a day after it answered (again soon while it has not). */
class CoreServices(
    val hearth: HearthInterface,
    val events: CoreEvents,
    val origin: String,
    val notes: NotesEvents = NotesEvents(),
    val tasks: TasksEvents = TasksEvents(),
    val bell: BellEvents = BellEvents(),
    val updater: (releaseKey: String) -> UpdaterInterface,
) {
    init {
        // The core takes one Notes, one Tasks and one bell observer: this
        // process's, from the start.
        hearth.notesObserve(notes)
        hearth.tasksObserve(tasks)
        hearth.bellObserve(bell)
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
