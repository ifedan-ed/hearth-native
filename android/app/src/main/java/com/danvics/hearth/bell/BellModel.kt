package com.danvics.hearth.bell

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.danvics.hearth.app.words
import com.danvics.hearth.core.AppNotification
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** The bell's list as the device has it: newest first, the unread count, Hearth's refusal if any. */
data class BellState(val items: List<AppNotification> = emptyList(), val unread: Int = 0, val failure: String? = null)

/**
 * Hearth's notifications in the app (the web's bell), kept by the core
 * (hearth-core-bell): Hearth's list is the truth and the device follows
 * it. Maintainer, 2026-12-10: a notification could not be deleted in the
 * app, and ones deleted on the web still showed. Each one is deleted or
 * marked read by a swipe, or all at once, offline too (the core queues
 * it); the list is read from the device whenever the core says it
 * changed ([changed]: a change made here, or Hearth's list read again,
 * which the core does live while the app is in front), so what is read
 * or deleted on the web or another device changes here within a moment.
 * The shade and the launcher's count follow the same changes, for the
 * whole process (Notifications.follow).
 */
class BellModel(private val core: HearthInterface, changed: Flow<Unit>) : ViewModel() {
    private val state = MutableStateFlow(BellState())

    /** The list as the device has it. */
    val bell: StateFlow<BellState> = state.asStateFlow()

    init {
        // The device's list at the first frame, with no network.
        read()
        viewModelScope.launch { changed.collect { read() } }
    }

    /**
     * Sends what is waiting and reads Hearth's list now (the bell
     * opened). Offline, the device's list stays.
     */
    fun refresh() {
        viewModelScope.launch {
            try {
                withContext(Dispatchers.IO) { core.bellRefresh() }
                state.value = state.value.copy(failure = null)
            } catch (e: CoreException.Offline) {
                // The list as the device has it stays.
            } catch (e: CoreException) {
                state.value = state.value.copy(failure = e.words())
            }
            read()
        }
    }

    /** Marks one read (a swipe, or a tap that opens it). */
    fun markRead(id: Long) = change { core.bellMarkRead(id) }

    /** Marks every one read. */
    fun markAllRead() = change { core.bellMarkRead(null) }

    /** Deletes one (a swipe): gone here at once, and on Hearth. */
    fun delete(id: Long) = change { core.bellDelete(id) }

    /** Deletes every one (Clear all). */
    fun clearAll() = change { core.bellClear() }

    /**
     * A change the person made: applied on the device by the core (which
     * queues it for Hearth), shown in the same frame.
     */
    private fun change(apply: () -> Unit) {
        try {
            apply()
            read()
        } catch (e: CoreException) {
            state.value = state.value.copy(failure = e.words())
        }
    }

    /** The list and the count from the device. */
    private fun read() {
        try {
            val page = core.bell()
            state.value = state.value.copy(items = page.items, unread = page.unread.toInt())
        } catch (e: CoreException) {
            // Signed out under the screen: the shell ends it.
        }
    }
}
