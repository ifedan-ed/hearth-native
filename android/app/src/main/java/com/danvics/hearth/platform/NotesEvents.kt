package com.danvics.hearth.platform

import com.danvics.hearth.core.NotesObserver
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.asSharedFlow

/**
 * The core's Notes observer as flows (one per core: `notesObserve` takes
 * one observer). The core calls from its own threads; Notes' screens
 * collect on the main thread. Nothing is replayed: a list shown later
 * reads the device's store itself.
 */
class NotesEvents : NotesObserver {
    private val lists = MutableSharedFlow<Unit>(extraBufferCapacity = 16)
    private val pages = MutableSharedFlow<String>(extraBufferCapacity = 256)
    private val renames = MutableSharedFlow<Pair<String, String>>(extraBufferCapacity = 16)
    private val made = MutableSharedFlow<Pair<Long, Long>>(extraBufferCapacity = 16)

    /** The lists changed: read them again if shown. */
    val listChanged: SharedFlow<Unit> = lists.asSharedFlow()

    /** An open page changed from elsewhere (its id): take its changes. */
    val pageChanged: SharedFlow<String> = pages.asSharedFlow()

    /** A page made on the device got Hearth's id (from, to). */
    val renamed: SharedFlow<Pair<String, String>> = renames.asSharedFlow()

    /** A notebook or section made on the device got Hearth's id (from, to). */
    val folderMade: SharedFlow<Pair<Long, Long>> = made.asSharedFlow()

    /**
     * Where an open page's work runs (`NoteEditor.run`): the process's,
     * not a screen's. Leaving a note ends its screen at once, and the run
     * must outlive it to send and save what is left after `close`
     * (cancelling it would drop the last words typed).
     */
    val pageWork: CoroutineScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    override fun notesChanged() {
        lists.tryEmit(Unit)
    }

    override fun noteChanged(id: String) {
        pages.tryEmit(id)
    }

    override fun noteRenamed(from: String, to: String) {
        renames.tryEmit(from to to)
    }

    override fun noteFolderMade(from: Long, to: Long) {
        made.tryEmit(from to to)
    }
}
