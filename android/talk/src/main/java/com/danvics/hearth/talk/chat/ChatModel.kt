package com.danvics.hearth.talk.chat

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.danvics.hearth.talk.model.Body
import com.danvics.hearth.talk.model.Day
import com.danvics.hearth.talk.model.Link
import com.danvics.hearth.talk.model.Message
import com.danvics.hearth.talk.model.Pinned
import com.danvics.hearth.talk.model.Room
import com.danvics.hearth.talk.model.TalkEvent
import com.danvics.hearth.talk.model.TalkService
import com.danvics.hearth.talk.model.MdBlock
import com.danvics.hearth.talk.model.markdownBlocks
import com.danvics.hearth.talk.model.words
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
     * A message. [first] and [last] place it in its run (one sender's
     * messages close together): a run's bubbles sit tight, only its last
     * has the tail, and in a [group] a member's name stands once at its
     * head and their picture once at its foot (docs/design.md, Hearth
     * Talk, "Bubbles"). [quoted] is the message the reply quotes, when it
     * is loaded (its photo's thumbnail is drawn in the quote).
     */
    data class Bubble(val message: Message, val first: Boolean, val last: Boolean, val quoted: Message?, val group: Boolean) : ChatItem {
        override val id: String get() = message.key

        /** A member's name stands at the head of their run in a group.
         *  (What no member wrote has its writer's line over the run.) */
        val showsName: Boolean get() = group && first && !message.own && message.senderId > 0

        /** The sender's picture stands beside the last bubble of their run in a group. */
        val showsAvatar: Boolean get() = group && last && !message.own

        /**
         * The message's own words (Body.words) as the blocks to draw;
         * empty for a message with no words of its own. Read by the core
         * when the bubble is first drawn and kept, not while folding: a
         * 10,000-message window folds inside its budget, and only the
         * bubbles on screen ask.
         */
        val blocks: List<MdBlock> by lazy(LazyThreadSafetyMode.PUBLICATION) { message.body.words?.let(::markdownBlocks).orEmpty() }

        /** The links in the message's words, in order, each once. */
        val links: List<Link>
            get() = blocks.flatMap { b -> b.spans + b.rows.flatten().flatten() }.mapNotNull { it.link }.distinctBy { it.address }
    }
}

/** What the chat's header says under the name. */
sealed interface Presence {
    data object None : Presence
    data object Online : Presence
    data class Typing(val names: List<String>) : Presence
    data class Members(val count: Int) : Presence
}

/**
 * The chat's state. [replyTo] is quoted above the field; [editing] is one's
 * own message whose words the field holds; [viewing] is a photo, sticker
 * or GIF open full screen. [pins] are the chat's pinned messages, newest
 * first, and [pinShown] the one its bar shows. [selected] is the messages
 * chosen while selecting (null: not selecting). [thread] is the root whose
 * thread is open over the chat.
 */
data class ChatUi(
    val room: Room? = null,
    val items: List<ChatItem> = emptyList(),
    val presence: Presence = Presence.None,
    val draft: String = "",
    val replyTo: Message? = null,
    val editing: Message? = null,
    val viewing: Message? = null,
    val olderToLoad: Boolean = true,
    val pins: List<Pinned> = emptyList(),
    val pinShown: Int = 0,
    val selected: Set<String>? = null,
    val thread: Message? = null,
    /** Find in chat: the words looked for (null: not finding) and the
     *  messages held that have them, newest first. */
    val finding: String? = null,
    val found: List<Message> = emptyList(),
    /** The chat's details are open over it. */
    val details: Boolean = false,
    /** What Send later came to, said once: when it goes, or why not. */
    val laterNote: LaterNote? = null,
    /** Send later's time zone: the person's (Hearth's Settings, as the
     *  web's), the device's until it is known or when none is set. */
    val zone: java.time.ZoneId = java.time.ZoneId.systemDefault(),
)

/** Send later's outcome, for the screen to say. */
sealed interface LaterNote {
    data class Scheduled(val atMs: Long) : LaterNote
    data class Failed(val message: String) : LaterNote
}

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

    /** The service, for the chat's thread (its own model, over the chat). */
    val talkService: TalkService get() = talk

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
        viewModelScope.launch { runCatching { talk.syncPins(roomId) } }
        viewModelScope.launch {
            val name = runCatching { talk.timeZone() }.getOrNull().orEmpty()
            val zone = name.takeIf { it.isNotBlank() }?.let { runCatching { java.time.ZoneId.of(it) }.getOrNull() }
            if (zone != null) state.update { it.copy(zone = zone) }
        }
    }

    fun setDraft(text: String) {
        val was = state.value.draft
        state.update { it.copy(draft = text) }
        if (text.length > was.length) talk.typing(roomId)
    }

    /** Sends the field's text (quoting [ChatUi.replyTo]), or, while
     *  editing, gives the message its new words. */
    fun send() {
        val s = state.value
        val text = s.draft.trim()
        if (text.isEmpty()) return
        val editing = s.editing
        if (editing != null) {
            if (text != (editing.body as? Body.Text)?.text) talk.edit(roomId, editing.key, text)
        } else {
            talk.sendText(roomId, text, s.replyTo?.key)
        }
        state.update { it.copy(draft = "", replyTo = null, editing = null) }
        reload()
    }

    /** Has Hearth send the field's words at [atMs] (sealed now, by the
     *  core); the field empties at once, and takes the words back on a
     *  refusal. */
    fun schedule(atMs: Long) {
        val text = state.value.draft.trim()
        if (text.isEmpty() || state.value.editing != null) return
        state.update { it.copy(draft = "", replyTo = null) }
        viewModelScope.launch {
            runCatching { talk.schedule(roomId, text, atMs) }
                .onSuccess { l -> state.update { it.copy(laterNote = LaterNote.Scheduled(l.atMs)) } }
                .onFailure { e -> state.update { it.copy(draft = text, laterNote = LaterNote.Failed(e.message.orEmpty())) } }
        }
    }

    fun laterNoted() = state.update { it.copy(laterNote = null) }

    /** Puts one's own message's words in the field to change them. */
    fun edit(m: Message) {
        val text = (m.body as? Body.Text)?.text ?: return
        if (!m.own || m.seq == 0L) return
        state.update { it.copy(editing = m, replyTo = null, draft = text) }
    }

    fun cancelEdit() = state.update { it.copy(editing = null, draft = "") }

    /** Pins a message for everyone in the chat, or unpins it. */
    fun pin(m: Message, on: Boolean) {
        viewModelScope.launch { runCatching { talk.setMessagePinned(roomId, m.key, on) } }
    }

    /** The pinned bar was tapped: the next pin (it wraps round). */
    fun nextPin() = state.update { if (it.pins.isEmpty()) it else it.copy(pinShown = (it.pinShown + 1) % it.pins.size) }

    /** Starts selecting with [m] chosen. */
    fun startSelect(m: Message) = state.update { it.copy(selected = setOf(m.key)) }

    /** Chooses or unchooses [m]; the last one unchosen ends selecting. */
    fun toggleSelect(m: Message) = state.update {
        val now = it.selected ?: return@update it
        val next = if (m.key in now) now - m.key else now + m.key
        it.copy(selected = next.ifEmpty { null })
    }

    fun endSelect() = state.update { it.copy(selected = null) }

    /** The chosen messages, in the chat's order. */
    fun selectedMessages(): List<Message> {
        val keys = state.value.selected ?: return emptyList()
        return state.value.items.mapNotNull { (it as? ChatItem.Bubble)?.message }.filter { it.key in keys }
    }

    /** The chosen messages' words, one per line, with their writers in a group. */
    fun selectedText(): String {
        val group = state.value.room?.kind == com.danvics.hearth.talk.model.RoomKind.Group
        return selectedMessages().mapNotNull { m ->
            val t = (m.body as? Body.Text)?.text ?: return@mapNotNull null
            if (group && !m.own) "${m.senderName}: $t" else t
        }.joinToString("\n")
    }

    /** Deletes the chosen messages: for everyone where each may be (one's
     *  own), else for me. */
    fun deleteSelected(forEveryone: Boolean) {
        for (m in selectedMessages()) talk.delete(roomId, m.key, forEveryone && m.canDeleteForEveryone)
        state.update { it.copy(selected = null) }
        reload()
    }

    fun forwardSelected(to: List<Long>) {
        val chosen = selectedMessages()
        state.update { it.copy(selected = null) }
        viewModelScope.launch { for (m in chosen) runCatching { talk.forward(roomId, m.key, to) } }
    }

    /** Find in chat: [query] looked for among the messages held; null
     *  closes it. */
    fun find(query: String?) = state.update {
        it.copy(finding = query, found = if (query.isNullOrBlank()) emptyList() else talk.find(roomId, query))
    }

    fun showDetails(on: Boolean) = state.update { it.copy(details = on) }

    /** The Copilot's draft of a reply to [m] in the field, to change and
     *  send (nothing is sent). */
    fun draft(m: Message) {
        viewModelScope.launch {
            runCatching { talk.draftReply(roomId, m.key) }.onSuccess { text -> state.update { it.copy(draft = text, replyTo = m, editing = null) } }
        }
    }

    /** Opens [m]'s thread over the chat; null closes it. */
    fun openThread(m: Message?) = state.update { it.copy(thread = m) }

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

    fun replyTo(m: Message?) = state.update { if (it.editing != null && m != null) it.copy(replyTo = m, editing = null, draft = "") else it.copy(replyTo = m) }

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
        val pins = talk.pins(roomId)
        state.update {
            // A line that is the same as before keeps its object: its words
            // stay read (Bubble.blocks) and the column sees it unchanged,
            // so an older page drawn in redraws none of the lines shown.
            val before = it.items.associateBy(ChatItem::id)
            val items = fold(messages, times, group = room?.kind == com.danvics.hearth.talk.model.RoomKind.Group)
                .map { line -> before[line.id]?.takeIf { old -> old == line } ?: line }
            it.copy(
                room = room,
                items = items,
                pins = pins,
                pinShown = if (it.pinShown < pins.size) it.pinShown else 0,
                // An open thread's root follows its changes (its count).
                thread = it.thread?.let { t -> messages.firstOrNull { m -> m.key == t.key } ?: t },
                presence = if (it.presence is Presence.Typing && room?.typing?.isNotEmpty() == true) it.presence else presence(room, room?.typing.orEmpty()),
            )
        }
        readWordsAhead(state.value.items)
    }

    /**
     * The new lines' words read by the core off the main thread, before
     * the column draws them (Bubble.blocks is read once, by whoever comes
     * first): a page flung into view then lays its lines out and nothing
     * more.
     */
    private fun readWordsAhead(items: List<ChatItem>) {
        viewModelScope.launch(kotlinx.coroutines.Dispatchers.Default) {
            for (line in items) (line as? ChatItem.Bubble)?.blocks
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
        const val RUN_GAP_MS = 5 * 60 * 1000L

        /**
         * The store's messages (newest last) as the column's lines: a day
         * line before each day's first message, each message placed in its
         * run, and each reply given the message it quotes when loaded.
         * [group]: the chat is a group (names and pictures stand by the runs).
         */
        fun fold(messages: List<Message>, times: Times, group: Boolean): List<ChatItem> {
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
                    group = group,
                )
            }
            return out
        }

        /** [b] follows [a] in one run: one sender, one day, close in time,
         *  and neither is a notice (which stands alone, centred). The
         *  server writes as one sender (0) under many names (bots, the
         *  Copilot), so the name must match too. */
        private fun sameRun(a: Message, b: Message, times: Times): Boolean =
            a.senderId == b.senderId && a.senderName == b.senderName && a.own == b.own &&
                times.dateOf(a.sentAtMs) == times.dateOf(b.sentAtMs) &&
                b.sentAtMs - a.sentAtMs <= RUN_GAP_MS &&
                a.body !is Body.Notice && b.body !is Body.Notice
    }
}

/** A file on the device to send, measured by the app (pictures' sizes). */
data class PickedFile(val path: String, val mime: String, val name: String, val width: Int, val height: Int)
