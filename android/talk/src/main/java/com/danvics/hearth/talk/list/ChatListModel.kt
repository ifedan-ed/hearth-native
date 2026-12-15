package com.danvics.hearth.talk.list

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.danvics.hearth.talk.model.Room
import com.danvics.hearth.talk.model.TalkEvent
import com.danvics.hearth.talk.model.TalkService
import com.danvics.hearth.talk.model.Times
import com.danvics.hearth.talk.model.When
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

/** One chat as its row (or its photo in the pinned row) shows it. */
data class RoomRow(val room: Room, val time: When?) {
    /** The pinned row's label: the first word of the name ("Ada"). */
    val shortName: String get() = room.name.trim().substringBefore(' ')
}

/**
 * The list's state. While searching, [rows] are the matches and [pinned]
 * is empty; otherwise the pinned chats stand above as photos and the
 * rows are the rest (pinned first is the core's order).
 */
data class ChatListUi(
    val pinned: List<RoomRow> = emptyList(),
    val rows: List<RoomRow> = emptyList(),
    val query: String = "",
) {
    val searching: Boolean get() = query.isNotBlank()
}

/**
 * The chat list: read from the store at once (the first frame needs no
 * network: budget 100 ms from the app's start), synced behind, and read
 * again whenever the core says the rooms changed. Swipes pin, mute and
 * mark read; the store changes first, so the row moves at once.
 */
class ChatListModel(private val talk: TalkService, private val times: Times) : ViewModel() {
    private val state = MutableStateFlow(ChatListUi())
    val ui: StateFlow<ChatListUi> = state.asStateFlow()

    init {
        reload()
        viewModelScope.launch {
            talk.events.collect { e -> if (e is TalkEvent.RoomsChanged || e is TalkEvent.Typing) reload() }
        }
        viewModelScope.launch { runCatching { talk.syncRooms() } }
    }

    /** The search field's text. */
    fun search(query: String) {
        state.value = fold(query)
    }

    fun togglePin(room: Room) {
        viewModelScope.launch { talk.setPinned(room.id, !room.pinned) }
    }

    fun toggleMute(room: Room) {
        viewModelScope.launch { runCatching { talk.setMuted(room.id, !room.muted) } }
    }

    fun markRead(room: Room) = talk.markRead(room.id)

    /** Leaves a group; the list loses it once Hearth's list comes back. */
    fun leave(room: Room) {
        viewModelScope.launch { runCatching { talk.leave(room.id) } }
    }

    /** Reads the store again (the core said something changed). */
    fun reload() {
        state.value = fold(state.value.query)
    }

    /** The store's rooms folded into the list's two parts. */
    private fun fold(query: String): ChatListUi {
        if (query.isNotBlank()) return ChatListUi(rows = talk.searchRooms(query).map(::row), query = query)
        val all = talk.rooms()
        val (pinned, rest) = all.partition { it.pinned }
        return ChatListUi(pinned = pinned.map(::row), rows = rest.map(::row), query = query)
    }

    private fun row(r: Room) = RoomRow(r, if (r.lastAtMs > 0) times.row(r.lastAtMs) else null)
}
