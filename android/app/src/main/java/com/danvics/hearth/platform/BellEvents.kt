package com.danvics.hearth.platform

import com.danvics.hearth.core.BellObserver
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.asSharedFlow

/**
 * The core's bell observer as a flow (one per core: `bellObserve` takes
 * one observer). The core calls from its own threads whenever Hearth's
 * notifications changed on the device (a change made here, Hearth's list
 * read again). Only that something changed matters, so a run of changes
 * waiting is one: whoever collects reads the device's list itself.
 */
class BellEvents : BellObserver {
    private val changes = MutableSharedFlow<Unit>(extraBufferCapacity = 1, onBufferOverflow = BufferOverflow.DROP_OLDEST)

    /** The list or the unread count changed: read them again. */
    val changed: SharedFlow<Unit> = changes.asSharedFlow()

    /**
     * Where the core's bell run loop runs (`bellRun`) and the shade
     * follows the bell: the process's, so neither ends with a screen.
     */
    val work: CoroutineScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    override fun bellChanged() {
        changes.tryEmit(Unit)
    }
}
