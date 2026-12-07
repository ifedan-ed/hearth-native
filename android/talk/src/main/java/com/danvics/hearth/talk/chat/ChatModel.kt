package com.danvics.hearth.talk.chat

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.danvics.hearth.talk.model.Body
import com.danvics.hearth.talk.model.Day
import com.danvics.hearth.talk.model.Message
import com.danvics.hearth.talk.model.Room
import com.danvics.hearth.talk.model.TalkEvent
import com.danvics.hearth.talk.model.TalkService
import com.danvics.hearth.talk.model.Times
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** One line of the chat's column. */
sealed interface ChatItem {
    val id: String

    /** The day's name above its first message. */
    data class DayLine(val day: Day, override val id: String) : ChatItem

    /**
     * A message. [first] and [last] place it in its run (the same sender's
     * messages close together): the corner facing a neighbour of the run is
     * small, so a run reads as one block, and only a run's first message
     * has the space above it. [quoted] is the message the reply quotes,
     * when it is loaded (its photo's thumbnail is drawn in the quote).
     */
    data class Bubble(val message: Message, val first: Boolean, val last: Boolean, val quoted: Message?) : ChatItem {
        override val id: String get() = message.key
    }
}

/** What the chat's header says under the name. */
sealed interface Presence {
    data object None : Presence
    data object Online : Presence
    data class Typing(val names: List<String>) : Presence
    data class Members(val count: Int) : Presence
}

/** The chat's state. [replyTo] is quoted above the field; [viewing] is a
 *  photo, sticker or GIF open full screen. */
data class ChatUi(
    val room: Room? = null,
    val items: List<ChatItem> = emptyList(),
    val presence: Presence = Presence.None,
    val draft: String = "",
    val replyTo: Message? = null,
    val viewing: Message? = null,
    val olderToLoad: Boolean = true,
)

/**
 * One chat: its last messages from the store at once (budget: 50 in
 * 100 ms), then synced; newer and older pages as the core reports and the
 * column scrolls. Sending is optimistic: the core returns the message
 * sealed and queued, and it is in the column in the same frame (budget
 * 16 ms); its ticks follow as the core reports.
 */
class ChatModel(
    private val talk: TalkService,
    private val times: Times,
    val roomId: Long,
) : ViewModel() {
    private val state = MutableStateFlow(ChatUi())
    val ui: StateFlow<ChatUi> = state.asStateFlow()

    /** How many of the newest messages are shown; grows a page at a time. */
    private var window = PAGE

    init {
        reload()
        talk.markRead(roomId)
        viewModelScope.launch {
            talk.events.collect { e ->
                when (e) {
                    is TalkEvent.RoomChanged -> if (e.roomId == roomId) reload()
                    is TalkEvent.Typing -> if (e.roomId == roomId) state.update { it.copy(presence = presence(it.room, e.names)) }
                    else -> Unit
                }
            }
        }
        viewModelScope.launch { runCatching { talk.syncRoom(roomId) } }
    }

    fun setDraft(text: String) {
        val was = state.value.draft
        state.update { it.copy(draft = text) }
        if (text.length > was.length) talk.typing(roomId)
    }

    /** Sends the field's text (quoting [ChatUi.replyTo]). */
    fun send() {
        val s = state.value
        val text = s.draft.trim()
        if (text.isEmpty()) return
        talk.sendText(roomId, text, s.replyTo?.key)
        state.update { it.copy(draft = "", replyTo = null) }
        reload()
    }

    /** Sends a file already on the device (a photo, a camera shot, a picked file). */
    fun sendFile(file: PickedFile) {
        talk.sendFile(roomId, file.path, file.mime, file.name, file.width, file.height, "", state.value.replyTo?.key)
        state.update { it.copy(replyTo = null) }
        reload()
    }

    /** Sends a recorded voice note (AAC in audio/mp4). */
    fun sendVoice(path: String, durationMs: Long, waveform: List<Int>) {
        talk.sendVoice(roomId, path, "audio/mp4", durationMs, waveform)
        reload()
    }

    fun replyTo(m: Message?) = state.update { it.copy(replyTo = m) }

    fun react(m: Message, emoji: String) {
        talk.react(roomId, m.key, emoji)
        reload()
    }

    fun delete(m: Message, forEveryone: Boolean) {
        talk.delete(roomId, m.key, forEveryone)
        reload()
    }

    fun forward(m: Message, to: List<Long>) {
        viewModelScope.launch { talk.forward(roomId, m.key, to) }
    }

    fun retry(m: Message) = talk.retry(roomId, m.key)

    /** Opens a photo, sticker or GIF full screen; null closes it. */
    fun view(m: Message?) = state.update { it.copy(viewing = m) }

    /** The column reached its top: the next older page. */
    fun loadOlder() {
        if (!state.value.olderToLoad) return
        val shown = state.value.items.count { it is ChatItem.Bubble }
        if (shown >= window) {
            window += PAGE
            reload()
            return
        }
        viewModelScope.launch {
            val more = runCatching { talk.loadOlder(roomId) }.getOrDefault(true)
            window += PAGE
            reload()
            if (!more) state.update { it.copy(olderToLoad = false) }
        }
    }

    /** The file of a message's attachment (a photo to draw, a voice note to play). */
    suspend fun attachment(m: Message): String = talk.attachment(roomId, m.key)

    private fun reload() {
        val room = talk.room(roomId)
        val messages = talk.messages(roomId, null, window)
        state.update {
            it.copy(
                room = room,
                items = fold(messages, times),
                presence = if (it.presence is Presence.Typing && room?.typing?.isNotEmpty() == true) it.presence else presence(room, room?.typing.orEmpty()),
            )
        }
    }

    private fun presence(room: Room?, typing: List<String>): Presence = when {
        room == null -> Presence.None
        typing.isNotEmpty() -> Presence.Typing(typing)
        room.kind == com.danvics.hearth.talk.model.RoomKind.Group -> Presence.Members(room.members)
        room.online -> Presence.Online
        else -> Presence.None
    }

    companion object {
        /** Messages per page. */
        const val PAGE = 50

        /** Two messages of one sender further apart than this start a new run. */
        const val RUN_GAP_MS = 10 * 60 * 1000L

        /**
         * The store's messages (newest last) as the column's lines: a day
         * line before each day's first message, each message placed in its
         * run, and each reply given the message it quotes when loaded.
         */
        fun fold(messages: List<Message>, times: Times): List<ChatItem> {
            val bySeq = HashMap<Long, Message>(messages.size)
            for (m in messages) if (m.seq > 0) bySeq[m.seq] = m
            val out = ArrayList<ChatItem>(messages.size + 8)
            var lastDay: java.time.LocalDate? = null
            for ((i, m) in messages.withIndex()) {
                val day = times.dateOf(m.sentAtMs)
                if (day != lastDay) {
                    out += ChatItem.DayLine(times.day(day), "day-$day")
                    lastDay = day
                }
                val prev = messages.getOrNull(i - 1)
                val next = messages.getOrNull(i + 1)
                out += ChatItem.Bubble(
                    message = m,
                    first = prev == null || !sameRun(prev, m, times),
                    last = next == null || !sameRun(m, next, times),
                    quoted = m.replyTo?.let { bySeq[it.seq] },
                )
            }
            return out
        }

        /** [b] follows [a] in one run: one sender, one day, close in time,
         *  and neither stands alone (a notice or a call line). The server
         *  writes as one sender (0) under many names (bots, the Copilot), so
         *  the name must match too. */
        private fun sameRun(a: Message, b: Message, times: Times): Boolean =
            a.senderId == b.senderId && a.senderName == b.senderName && a.own == b.own &&
                times.dateOf(a.sentAtMs) == times.dateOf(b.sentAtMs) &&
                b.sentAtMs - a.sentAtMs <= RUN_GAP_MS &&
                a.body !is Body.Notice && b.body !is Body.Notice && a.body !is Body.Call && b.body !is Body.Call
    }
}

/** A file on the device to send, measured by the app (pictures' sizes). */
data class PickedFile(val path: String, val mime: String, val name: String, val width: Int, val height: Int)
