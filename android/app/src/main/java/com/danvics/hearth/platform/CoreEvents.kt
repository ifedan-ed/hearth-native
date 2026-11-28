package com.danvics.hearth.platform

import com.danvics.hearth.core.CoreObserver
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.asSharedFlow

/**
 * The core's observer as flows. The core calls from its own threads; the
 * screens collect on the main thread. Nothing is replayed: a screen that
 * starts later reads the store itself, and an activity started after a
 * sign-out finds no kept session.
 */
class CoreEvents : CoreObserver {
    private val changed = MutableSharedFlow<String>(extraBufferCapacity = 64)
    private val gone = MutableSharedFlow<Unit>(extraBufferCapacity = 1)

    /** Paths whose cached rows changed. */
    val folderChanged: SharedFlow<String> = changed.asSharedFlow()

    /** Hearth ended the session (401 `unauthorized`). */
    val signedOut: SharedFlow<Unit> = gone.asSharedFlow()

    override fun folderChanged(path: String) {
        changed.tryEmit(path)
    }

    override fun signedOut() {
        gone.tryEmit(Unit)
    }
}
