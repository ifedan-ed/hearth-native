package com.danvics.hearth.files

import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.PendingChange
import com.danvics.hearth.core.Resolution
import com.danvics.hearth.core.TransferInfo
import com.danvics.hearth.platform.CoreEvents
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * The transfers screen: uploads and downloads with their progress (the
 * core's observer), conflicts to settle, failures to retry, and changes
 * made offline that Hearth refused, to drop. [wake] starts the
 * background sending after a change.
 */
class TransfersModel(
    private val core: HearthInterface,
    events: CoreEvents,
    private val wake: () -> Unit = {},
) : ViewModel() {
    /** Unfinished transfers, and those finished in the last minute. */
    var transfers by mutableStateOf<List<TransferInfo>>(emptyList())
        private set

    /** Changes Hearth refused (waiting ones go by themselves). */
    var refused by mutableStateOf<List<PendingChange>>(emptyList())
        private set

    /** Bytes done per transfer under way. */
    val progress: StateFlow<Map<Long, Long>> = events.progress

    /** Bytes a second per transfer under way. */
    val speed: StateFlow<Map<Long, Long>> = events.speed

    init {
        reload()
        viewModelScope.launch { events.transfersChanged.collect { reload() } }
        // One that waited (its row says for what) moves again.
        viewModelScope.launch {
            var before = events.progress.value
            events.progress.collect { now ->
                val waited = transfers.filter { it.state == com.danvics.hearth.core.TransferState.QUEUED && it.error.isNotEmpty() }
                if (waited.any { now[it.id] != before[it.id] }) reload()
                before = now
            }
        }
    }

    fun reload() {
        try {
            transfers = core.transfers().filter { it.state != com.danvics.hearth.core.TransferState.CANCELLED }
            refused = core.pendingChanges().filter { it.refused }
        } catch (e: CoreException) {
            Log.w("hearth.transfers", "read", e)
        }
    }

    /** Transfers to show a mark for (not done). */
    val active: Int get() = transfers.count { it.state != com.danvics.hearth.core.TransferState.DONE } + refused.size

    fun resolve(t: TransferInfo, how: Resolution) = then { core.resolveConflict(t.id, how) }

    fun retry(t: TransferInfo) = then { core.retryTransfer(t.id) }

    fun cancel(t: TransferInfo) = then { core.cancelTransfer(t.id) }

    fun drop(p: PendingChange) {
        viewModelScope.launch {
            try {
                withContext(Dispatchers.Default) { core.dropPending(p.n) }
            } catch (e: CoreException) {
                Log.w("hearth.transfers", "drop", e)
            }
            reload()
        }
    }

    private fun then(block: () -> Unit) {
        try {
            block()
        } catch (e: CoreException) {
            Log.w("hearth.transfers", "change", e)
        }
        reload()
        wake()
    }
}
