package com.danvics.hearth.talk.chat

import androidx.lifecycle.ViewModel
import com.danvics.hearth.core.TalkQueueItem
import com.danvics.hearth.core.talkNextVoice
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
import com.danvics.hearth.talk.model.said
import com.danvics.hearth.talk.model.words
import com.danvics.hearth.talk.model.Times
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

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
    /** Why something was not sent or forwarded, said once ("": no reason known). */
    val problem: String? = null,
    /** Send later's time zone: the person's (Hearth's Settings, as the
     *  web's), the device's until it is known or when none is set. */
    val zone: java.time.ZoneId = java.time.ZoneId.systemDefault(),
    /** The preview of the draft's link, made by this device, shown over
     *  the field and sent with the words. */
    val linkPreview: com.danvics.hearth.talk.model.LinkPreviewDraft? = null,
    /** Voice notes' words as this device recognised them, by key, and those
     *  being recognised now. */
    val words: Map<String, String> = emptyMap(),
    val transcribing: Set<String> = emptySet(),
    /** The voice note playing (the column keeps it in view), and those
     *  this device has played (others' unplayed ones show a dot). */
    val playingVoice: String? = null,
    val played: Set<String> = emptySet(),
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
    /** Where files are copied and sealed: never the main thread. */
    private val copying: CoroutineDispatcher = Dispatchers.IO,
) : ViewModel() {
    private val state = MutableStateFlow(ChatUi())
    val ui: StateFlow<ChatUi> = state.asStateFlow()

    /** The service, for the chat's thread (its own model, over the chat). */
    val talkService: TalkService get() = talk

    /** How many of the newest messages are shown; grows a page at a time. */
    private var window = PAGE
    // Keep a restart that happens while the last HTTP attempt is still in flight.
    private val streams = MutableStateFlow(0L)

    /** How many times the event stream opened: one more, and the
     *  connection is back. */
    val reconnects: StateFlow<Long> = streams.asStateFlow()

    /** Only the mounted chat listens. A list refresh includes the last
     *  bubble alone, so also fetch the page missed during the gap. */
    suspend fun watchStream() {
        streams.collect { opened ->
            if (opened > 0) runCatching { talk.syncRoom(roomId) }
        }
    }

    /** The screen cancels this on pause, cover or a change of visible
     *  bubble. After two short retries, wait for a new event stream. */
    suspend fun readVisible(seq: Long) {
        var retries = 0
        while (true) {
            val stream = streams.value
            try {
                talk.readVisible(roomId, seq)
                return
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                if (retries < 2) {
                    delay(if (retries == 0) 1_000L else 2_000L)
                    retries++
                } else {
                    streams.first { it != stream }
                    retries = 0
                }
            }
        }
    }

    init {
        reload()
        viewModelScope.launch {
            talk.events.collect { e ->
                when (e) {
                    TalkEvent.StreamResumed -> streams.update { it + 1 }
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
        if (text == was) return
        // Every change of the person's own: a correction, or a word swiped
        // over a longer one, is writing too.
        if (text.isNotEmpty()) talk.typing(roomId)
        followLink()
    }

    /** Another app shared [text] ("": files alone) to this chat: the words
     *  go into the field, after any there, for the person to send. What was
     *  open over the chat closes, an edit under way too. */
    fun shared(text: String) {
        if (state.value.editing != null) cancelEdit()
        state.update { it.copy(selected = null, finding = null, found = emptyList(), details = false, thread = null, viewing = null) }
        if (text.isNotEmpty()) setDraft(listOf(state.value.draft.trimEnd(), text).filter(String::isNotEmpty).joinToString("\n"))
    }

    // --- Format (the selection's menu, as Telegram's) ------------------------

    /** A Format mark over the selection [start]..[end] (UTF-16, as the
     *  field counts): the draft changes; it and the selection to show come back. */
    fun format(mark: DraftMark, start: Int, end: Int): Pair<String, Pair<Int, Int>> {
        val edited = Drafts.apply(mark, state.value.draft, start, end)
        setDraft(edited.first)
        return edited
    }

    // --- Link previews (made by this device, as Telegram's and Signal's) -----

    /** Previews are made (the person's setting; on unless turned off). */
    var makesPreviews = true
    /** The pause after typing before the page is fetched. */
    var previewPauseMs = 600L
    private var dismissedLink: String? = null
    private var previewing: kotlinx.coroutines.Job? = null

    /** The person took the preview away: the words go without it. */
    fun dismissPreview() {
        dismissedLink = state.value.linkPreview?.url
        previewing?.cancel()
        state.update { it.copy(linkPreview = null) }
    }

    /** Fetches the preview of the draft's first link once typing pauses. */
    private fun followLink() {
        val s = state.value
        val link = if (makesPreviews && s.editing == null) Drafts.firstLink(s.draft) else null
        if (link == s.linkPreview?.url) return
        previewing?.cancel()
        state.update { it.copy(linkPreview = null) }
        if (link == null || link == dismissedLink) return
        val text = s.draft
        previewing = viewModelScope.launch {
            kotlinx.coroutines.delay(previewPauseMs)
            val made = runCatching { talk.linkPreview(text) }.getOrNull()
            if (Drafts.firstLink(state.value.draft) == link) state.update { it.copy(linkPreview = made) }
        }
    }

    /** Waits for the preview being made (tests). */
    suspend fun previewSettled() {
        previewing?.join()
    }

    // --- Voice notes one after another (as WhatsApp plays them) -------------

    /** A voice note started playing: marked played, kept in view. */
    fun voiceStarted(m: Message) {
        if (!m.own) talk.markVoicePlayed(roomId, m.key)
        state.update { it.copy(playingVoice = m.key, played = it.played + m.key) }
    }

    /** Playing stopped (paused, or the run ended). */
    fun voiceStopped() = state.update { it.copy(playingVoice = null) }

    /** Whether a voice note has been played here (one's own count as played). */
    fun voicePlayed(m: Message): Boolean = m.own || m.key in state.value.played || talk.voicePlayed(roomId, m.key)

    /** The voice note to play after [m] (the core's rule: the next message,
     *  if a voice note; never past one of another kind). */
    fun nextVoice(m: Message): Message? {
        val shown = state.value.items.filterIsInstance<ChatItem.Bubble>().map { it.message }
        val key = talkNextVoice(shown.map { TalkQueueItem(it.key, it.body is Body.Voice) }, m.key) ?: return null
        return shown.firstOrNull { it.key == key }
    }

    // --- Voice notes' words (on this device only) ----------------------------

    /** The device's on-device recognition, when it has one. */
    var recognizer: VoiceRecognizer? = null
    /** Voice notes are transcribed as they show (the setting; off unless turned on). */
    var transcribesByItself = false
    private var autoRun: kotlinx.coroutines.Job? = null

    /** Whether Transcribe is offered for the message. */
    fun canTranscribe(m: Message): Boolean {
        val s = state.value
        return m.body is Body.Voice && recognizer?.available == true && (m.seq > 0 || m.own) &&
            m.key !in s.words && m.key !in s.transcribing
    }

    /** Recognises a voice note's words on this device and keeps them in
     *  the device's cache (never sent); shown under its bubble. */
    suspend fun transcribe(m: Message) {
        val r = recognizer ?: return
        if (m.body !is Body.Voice || !r.available || m.key in state.value.transcribing) return
        state.update { it.copy(transcribing = it.transcribing + m.key) }
        try {
            val file = talk.attachment(roomId, m.key)
            val words = r.words(file).trim()
            talk.keepTranscript(roomId, m.key, words)
            state.update { it.copy(words = it.words + (m.key to words)) }
        } catch (e: Exception) {
            if (e is kotlinx.coroutines.CancellationException) throw e
        } finally {
            state.update { it.copy(transcribing = it.transcribing - m.key) }
        }
    }

    fun transcribeLater(m: Message) {
        viewModelScope.launch { transcribe(m) }
    }

    /** Reads the words kept for the voice notes shown; transcribes the
     *  others when the setting says so, newest first, one at a time. */
    private fun readWords(messages: List<Message>) {
        val kept = HashMap<String, String>()
        val waiting = ArrayList<Message>()
        for (m in messages) {
            if (m.body !is Body.Voice || m.key in state.value.words) continue
            val words = talk.transcript(roomId, m.key)
            if (words != null) kept[m.key] = words else if (m.seq > 0 || m.own) waiting += m
        }
        if (kept.isNotEmpty()) state.update { it.copy(words = it.words + kept) }
        if (!transcribesByItself || recognizer?.available != true || waiting.isEmpty() || autoRun?.isActive == true) return
        autoRun = viewModelScope.launch { for (m in waiting.asReversed()) if (m.key !in state.value.words) transcribe(m) }
    }

    /** Sends the field's text (quoting [ChatUi.replyTo]), or, while
     *  editing, gives the message its new words. */
    fun send() {
        val s = state.value
        val text = s.draft.trim()
        if (text.isEmpty()) return
        val editing = s.editing
        val sent = tried {
            if (editing != null) {
                if (text != (editing.body as? Body.Text)?.text) talk.edit(roomId, editing.key, text)
            } else {
                val card = s.linkPreview?.takeIf { text.contains(it.url) }
                if (card != null) talk.sendText(roomId, text, s.replyTo?.key, card) else talk.sendText(roomId, text, s.replyTo?.key)
            }
        }
        // Not sent: the words stay in the field, to send again.
        if (!sent) return
        previewing?.cancel()
        val left = afterEdit()
        state.update { it.copy(draft = left, replyTo = null, editing = null, linkPreview = null) }
        reload()
    }

    /** Has Hearth send the field's words at [atMs] (sealed now, by the
     *  core); the field empties at once, and takes the words back on a
     *  refusal, before what was written meanwhile. */
    fun schedule(atMs: Long) {
        val text = state.value.draft.trim()
        if (text.isEmpty() || state.value.editing != null) return
        state.update { it.copy(draft = "", replyTo = null) }
        viewModelScope.launch {
            runCatching { talk.schedule(roomId, text, atMs) }
                .onSuccess { l -> state.update { it.copy(laterNote = LaterNote.Scheduled(l.atMs)) } }
                .onFailure { e ->
                    handBack(text)
                    state.update { it.copy(laterNote = LaterNote.Failed(e.said())) }
                }
        }
    }

    /** Words refused while another message was being edited: they wait for
     *  the field. */
    private var refused = ""

    /** Refused words back in the field. */
    private fun handBack(text: String) {
        if (state.value.editing != null) refused = lines(refused, text)
        else state.update { it.copy(draft = lines(text, it.draft)) }
    }

    private fun lines(first: String, then: String) = listOf(first, then).filter(String::isNotBlank).joinToString("\n")

    /** What the field holds once an edit is over. */
    private fun afterEdit(): String = refused.also { refused = "" }

    fun laterNoted() = state.update { it.copy(laterNote = null) }

    /** Puts one's own message's words in the field to change them. */
    fun edit(m: Message) {
        val text = (m.body as? Body.Text)?.text ?: return
        if (!m.own || m.seq == 0L) return
        state.update { it.copy(editing = m, replyTo = null, draft = text) }
    }

    fun cancelEdit() {
        val left = afterEdit()
        state.update { it.copy(editing = null, draft = left) }
    }

    /** Pins a message for everyone in the chat, or unpins it. */
    fun pin(m: Message, on: Boolean) {
        viewModelScope.launch { attempt { talk.setMessagePinned(roomId, m.key, on) } }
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
        tried { for (m in selectedMessages()) talk.delete(roomId, m.key, forEveryone && m.canDeleteForEveryone) }
        state.update { it.copy(selected = null) }
        reload()
    }

    fun forwardSelected(to: List<Long>) {
        val chosen = selectedMessages()
        state.update { it.copy(selected = null) }
        viewModelScope.launch { for (m in chosen) attempt { talk.forward(roomId, m.key, to) } }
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
            attempt {
                val text = talk.draftReply(roomId, m.key)
                state.update { it.copy(draft = text, replyTo = m, editing = null) }
            }
        }
    }

    /** Opens [m]'s thread over the chat; null closes it. */
    fun openThread(m: Message?) = state.update { it.copy(thread = m) }

    /**
     * Sends files already on the device (photos, a camera shot, picked
     * files). [files] copies and measures them, off the main thread (a film
     * takes seconds). One the chat does not take (larger than 25 MB) is
     * said and the others go.
     */
    fun sendFiles(files: () -> List<PickedFile>) {
        val replyTo = state.value.replyTo?.key
        state.update { it.copy(replyTo = null) }
        viewModelScope.launch {
            for (f in withContext(copying) { files() }) {
                attempt { withContext(copying) { talk.sendFile(roomId, f.path, f.mime, f.name, f.width, f.height, "", replyTo) } }
                reload()
            }
        }
    }

    /** Runs [work]; a refusal is said on the screen, never thrown at it. */
    private suspend fun attempt(work: suspend () -> Unit) {
        try {
            work()
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            say(e.said())
        }
    }

    /** As [attempt], for what the store does at once; whether it was done. */
    private fun tried(work: () -> Unit): Boolean = try {
        work()
        true
    } catch (e: Exception) {
        say(e.said())
        false
    }

    fun say(problem: String) = state.update { it.copy(problem = problem) }

    fun said() = state.update { it.copy(problem = null) }

    /** Sends a recorded voice note (AAC in audio/mp4). */
    fun sendVoice(path: String, durationMs: Long, waveform: List<Int>) {
        viewModelScope.launch {
            attempt { talk.sendVoice(roomId, path, "audio/mp4", durationMs, waveform) }
            reload()
        }
    }

    fun replyTo(m: Message?) {
        if (m != null && state.value.editing != null) cancelEdit()
        state.update { it.copy(replyTo = m) }
    }

    fun react(m: Message, emoji: String) {
        tried { talk.react(roomId, m.key, emoji) }
        reload()
    }

    fun delete(m: Message, forEveryone: Boolean) {
        tried { talk.delete(roomId, m.key, forEveryone) }
        reload()
    }

    fun forward(m: Message, to: List<Long>) {
        viewModelScope.launch { attempt { talk.forward(roomId, m.key, to) } }
    }

    fun retry(m: Message) {
        tried { talk.retry(roomId, m.key) }
    }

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

    /** The file of a message's link preview picture (from the chat's sealed
     *  copy), asked for until it is here ([PictureRetry.file]). */
    suspend fun previewPicture(m: Message, shown: suspend () -> Unit = {}): String? =
        PictureRetry.file(streams, shown) { talk.previewPicture(roomId, m.key) }

    /** The file of a message's picture to draw, asked for until it is here
     *  ([PictureRetry.file]). */
    suspend fun picture(m: Message, shown: suspend () -> Unit = {}): String? =
        PictureRetry.file(streams, shown) { attachment(m) }

    /** The file of a message's attachment (a file to open, a voice note to play). */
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
        readWords(messages)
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
         *  and neither stands alone. The server writes as one sender (0)
         *  under many names (bots, the Copilot), so the name must match
         *  too. */
        private fun sameRun(a: Message, b: Message, times: Times): Boolean =
            a.senderId == b.senderId && a.senderName == b.senderName && a.own == b.own &&
                times.dateOf(a.sentAtMs) == times.dateOf(b.sentAtMs) &&
                b.sentAtMs - a.sentAtMs <= RUN_GAP_MS &&
                !standsAlone(a) && !standsAlone(b)

        /** A notice (centred, muted) or a call's line: never part of a
         *  run, so the gap between runs stands around it (a call is an
         *  event, not part of what was said). */
        private fun standsAlone(m: Message): Boolean = m.body is Body.Notice || m.body is Body.Call
    }
}

/** A file on the device to send, measured by the app (pictures' sizes). */
data class PickedFile(val path: String, val mime: String, val name: String, val width: Int, val height: Int)
