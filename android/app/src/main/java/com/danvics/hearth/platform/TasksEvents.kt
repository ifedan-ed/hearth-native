package com.danvics.hearth.platform

import com.danvics.hearth.core.TasksObserver
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.asSharedFlow

/**
 * The core's Tasks observer as flows (one per core: `tasksObserve` takes
 * one observer). The core calls from its own threads; Tasks' screens
 * collect on the main thread. Nothing is replayed: a screen shown later
 * reads the device's store itself.
 */
class TasksEvents : TasksObserver {
    private val changes = MutableSharedFlow<Unit>(extraBufferCapacity = 16)
    private val renames = MutableSharedFlow<Pair<String, String>>(extraBufferCapacity = 16)
    private val refusals = MutableSharedFlow<String>(extraBufferCapacity = 8)

    /** The tasks or lists changed: read them again if shown. */
    val changed: SharedFlow<Unit> = changes.asSharedFlow()

    /** A task made or moved on the device got Hearth's id (from, to). */
    val renamed: SharedFlow<Pair<String, String>> = renames.asSharedFlow()

    /** Hearth refused a change (its words). */
    val refused: SharedFlow<String> = refusals.asSharedFlow()

    /**
     * Where the core's Tasks run loop runs (`tasksRun`): the process's, so
     * leaving the Tasks screen does not cut a send short; the shell
     * starts it while the app is in front and stops it when it leaves.
     */
    val work: CoroutineScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    override fun tasksChanged() {
        changes.tryEmit(Unit)
    }

    override fun taskRenamed(from: String, to: String) {
        renames.tryEmit(from to to)
    }

    override fun tasksRefused(words: String) {
        refusals.tryEmit(words)
    }
}
