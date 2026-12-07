package com.danvics.hearth.bell

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.danvics.hearth.app.words
import com.danvics.hearth.core.AppNotification
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

/** The bell's list as last read: newest first, the unread count, Hearth's refusal if any. */
data class BellState(val items: List<AppNotification> = emptyList(), val unread: Int = 0, val failure: String? = null)

/**
 * Hearth's notifications in the app (Maintainer, 2026-12-07: "no way to clear
 * Hearth's notifications"): the web bell's list, each one opened by a tap,
 * marked read by a swipe, or all at once. [badge] is told the unread count
 * each time the list is read (Android clears Hearth's shown notifications
 * when none are left, Notifications.badge).
 */
class BellModel(private val core: HearthInterface, private val badge: (Int) -> Unit) : ViewModel() {
    private val state = MutableStateFlow(BellState())

    /** The list as last read. */
    val bell: StateFlow<BellState> = state.asStateFlow()

    /** Reads the list and the count again. */
    fun load() {
        viewModelScope.launch { read() }
    }

    /** Marks one read (a swipe, or a tap that opens it). */
    fun markRead(id: Long) = mark(id)

    /** Marks every one read. */
    fun markAllRead() = mark(null)

    private fun mark(id: Long?) {
        viewModelScope.launch {
            try {
                core.markNotificationsRead(id)
            } catch (e: CoreException.Offline) {
                return@launch
            } catch (e: CoreException) {
                state.value = state.value.copy(failure = e.words())
                return@launch
            }
            read()
        }
    }

    private suspend fun read() {
        try {
            val page = core.notifications()
            state.value = BellState(page.items, page.unread.toInt())
            badge(page.unread.toInt())
        } catch (e: CoreException.Offline) {
            // Offline: the list as last read stays.
        } catch (e: CoreException) {
            state.value = state.value.copy(failure = e.words())
        }
    }
}
