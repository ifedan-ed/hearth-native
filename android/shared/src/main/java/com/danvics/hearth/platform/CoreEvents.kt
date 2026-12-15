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
    private val wipedFlow = MutableSharedFlow<Unit>(extraBufferCapacity = 1)
    private val transfers = MutableSharedFlow<Unit>(extraBufferCapacity = 16)
    private val bytes = MutableStateFlow<Map<Long, Long>>(emptyMap())
    private val rates = MutableStateFlow<Map<Long, Long>>(emptyMap())

    /** Paths whose cached rows changed. */
    val folderChanged: SharedFlow<String> = changed.asSharedFlow()

    /** Hearth ended the session (401 `unauthorized`). */
    val signedOut: SharedFlow<Unit> = gone.asSharedFlow()

    /** Hearth wiped this device (401 `device_wiped`), after [onWiped] has
     *  deleted the app's own data: back to sign-in. */
    val wiped: SharedFlow<Unit> = wipedFlow.asSharedFlow()

    /** Deletes what the app holds for the account when the device is
     *  wiped (DeviceWipe), on the core's thread, before [wiped] is heard. */
    @Volatile var onWiped: (() -> Unit)? = null

    /** The transfers changed (added, finished, failed, in conflict). */
    val transfersChanged: SharedFlow<Unit> = transfers.asSharedFlow()

    /** Bytes done of each transfer under way, by its id. */
    val progress: StateFlow<Map<Long, Long>> = bytes.asStateFlow()

    /** Each moving transfer's speed in bytes a second (0 until the core
     *  has a span to tell), by its id. */
    val speed: StateFlow<Map<Long, Long>> = rates.asStateFlow()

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

    override fun wiped() {
        onWiped?.invoke()
        wipedFlow.tryEmit(Unit)
    }

    override fun transfersChanged() {
        transfers.tryEmit(Unit)
    }

    override fun transferProgress(id: Long, done: Long, size: Long, perSecond: Long) {
        bytes.value = bytes.value + (id to done)
        rates.value = rates.value + (id to perSecond)
    }

    /** A line for the transfer log: the device's log (logcat's System.err;
     *  Android keeps no diagnostics of its own yet, and the JVM tests have
     *  no android.util.Log), never a screen. */
    override fun transferNotice(text: String) {
        System.err.println("HearthTransfers: $text")
    }
}
