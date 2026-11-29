package com.danvics.hearth.platform

import com.danvics.hearth.core.CoreObserver
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * The core's observer as flows. The core calls from its own threads; the
 * screens, the workers and the documents provider collect. Nothing is
 * replayed but the progress map: a screen that starts later reads the
 * store itself.
 */
class CoreEvents : CoreObserver {
    private val changed = MutableSharedFlow<String>(extraBufferCapacity = 256)
    private val gone = MutableSharedFlow<Unit>(extraBufferCapacity = 1)
    private val transfers = MutableSharedFlow<Unit>(extraBufferCapacity = 16)
    private val bytes = MutableStateFlow<Map<Long, Long>>(emptyMap())

    /** Paths whose cached rows changed. */
    val folderChanged: SharedFlow<String> = changed.asSharedFlow()

    /** Hearth ended the session (401 `unauthorized`). */
    val signedOut: SharedFlow<Unit> = gone.asSharedFlow()

    /** The transfers changed (added, finished, failed, in conflict). */
    val transfersChanged: SharedFlow<Unit> = transfers.asSharedFlow()

    /** Bytes done of each transfer under way, by its id. */
    val progress: StateFlow<Map<Long, Long>> = bytes.asStateFlow()

    /** Others who want to hear of folder changes on the core's thread
     *  (the documents provider's notifyChange). */
    @Volatile var onFolderChanged: ((String) -> Unit)? = null

    override fun folderChanged(path: String) {
        changed.tryEmit(path)
        onFolderChanged?.invoke(path)
    }

    override fun signedOut() {
        gone.tryEmit(Unit)
    }

    override fun transfersChanged() {
        transfers.tryEmit(Unit)
    }

    override fun transferProgress(id: Long, done: Long, size: Long) {
        bytes.value = bytes.value + (id to done)
    }
}
