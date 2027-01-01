package com.danvics.hearth.talk.list

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.danvics.hearth.talk.model.Room
import com.danvics.hearth.talk.model.TalkEvent
import com.danvics.hearth.talk.model.TalkService
import com.danvics.hearth.talk.model.Times
import com.danvics.hearth.talk.model.When
import com.danvics.hearth.talk.model.said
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
class ChatListModel(
    private val talk: TalkService,
    private val times: Times,
    private val clearRead: (Set<Long>, Long) -> Unit = { _, _ -> },
) : ViewModel() {
    private val state = MutableStateFlow(ChatListUi())
    val ui: StateFlow<ChatListUi> = state.asStateFlow()
    // Keep the full list even while searching. A single event refresh
    // supplies both the notification checks and the filtered rows.
    private var rooms = emptyList<Room>()
    private val unread = mutableSetOf<Long>()
    private var lastListMs = 0L

    init {
        reload()
        viewModelScope.launch {
            talk.events.collect { e ->
                when (e) {
                    TalkEvent.RoomsChanged -> reload()
                    is TalkEvent.Typing -> {
                        rooms = talk.rooms()
                        state.value = fold(state.value.query)
                    }
                    else -> Unit
                }
            }
        }
        viewModelScope.launch { runCatching { talk.syncRooms() } }
    }

    /** The search field's text. */
    fun search(query: String) {
        state.value = fold(query)
    }

    /** [refused] is given the reason when it was not done, here and below. */
    fun togglePin(room: Room, refused: (String) -> Unit) {
        viewModelScope.launch { runCatching { talk.setPinned(room.id, !room.pinned) }.onFailure { e -> refused(e.said()) } }
    }

    fun toggleMute(room: Room, refused: (String) -> Unit) {
        viewModelScope.launch { runCatching { talk.setMuted(room.id, !room.muted) }.onFailure { e -> refused(e.said()) } }
    }

    fun markRead(room: Room) = talk.markRead(room.id)

    /** Leaves a group; the list loses it once Hearth's list comes back. */
    fun leave(room: Room, refused: (String) -> Unit) {
        viewModelScope.launch { runCatching { talk.leave(room.id) }.onFailure { e -> refused(e.said()) } }
    }

    /** Deletes a chat; [refused] is given Hearth's reason when it is not
     *  (a call going on in it). */
    fun deleteChat(room: Room, forEveryone: Boolean, refused: (String) -> Unit) {
        viewModelScope.launch {
            runCatching { talk.deleteChat(room.id, forEveryone) }.onFailure { e -> refused(e.said()) }
        }
    }

    /** Reads the store again (the core said something changed). */
    fun reload() {
        // A server list can settle an old notification even when the
        // count was already zero in the cache. Use the request's start,
        // so a push that beat the reply stays. Other changes need an
        // actual unread-to-read transition. A filter can hide either.
        val requested = talk.listRequestedMs()
        val fresh = requested > lastListMs
        val before = if (fresh) requested else System.currentTimeMillis()
        rooms = talk.rooms()
        val read = mutableSetOf<Long>()
        for (room in rooms) {
            if (room.unread > 0) unread.add(room.id)
            else if (unread.remove(room.id) || fresh) read.add(room.id)
        }
        if (fresh) lastListMs = requested
        if (read.isNotEmpty()) clearRead(read, before)
        state.value = fold(state.value.query)
    }

    /** The store's rooms folded into the list's two parts. */
    private fun fold(query: String): ChatListUi {
        if (query.isNotBlank()) return ChatListUi(rows = talk.searchRooms(rooms, query).map(::row), query = query)
        val (pinned, rest) = rooms.partition { it.pinned }
        return ChatListUi(pinned = pinned.map(::row), rows = rest.map(::row), query = query)
    }

    private fun row(r: Room) = RoomRow(r, if (r.lastAtMs > 0) times.row(r.lastAtMs) else null)
}
