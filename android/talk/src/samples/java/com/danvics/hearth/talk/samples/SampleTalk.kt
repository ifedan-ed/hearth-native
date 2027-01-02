package com.danvics.hearth.talk.samples

import com.danvics.hearth.talk.model.Body
import com.danvics.hearth.talk.model.Comic
import com.danvics.hearth.talk.model.GifItem
import com.danvics.hearth.talk.model.LinkCard
import com.danvics.hearth.talk.model.LinkPreviewDraft
import com.danvics.hearth.talk.model.PickerSticker
import com.danvics.hearth.talk.model.StickerPack
import com.danvics.hearth.talk.model.StickerPicker
import com.danvics.hearth.talk.model.Later
import com.danvics.hearth.talk.model.Call
import com.danvics.hearth.talk.model.CallBreakouts
import com.danvics.hearth.talk.model.CallJoin
import com.danvics.hearth.talk.model.KeyState
import com.danvics.hearth.talk.model.Kind
import com.danvics.hearth.talk.model.Media
import com.danvics.hearth.talk.model.MediaKind
import com.danvics.hearth.talk.model.Member
import com.danvics.hearth.talk.model.Message
import com.danvics.hearth.talk.model.PasskeyRequest
import com.danvics.hearth.talk.model.Pinned
import com.danvics.hearth.talk.model.Person
import com.danvics.hearth.talk.model.Preview
import com.danvics.hearth.talk.model.Quote
import com.danvics.hearth.talk.model.Reaction
import com.danvics.hearth.talk.model.Room
import com.danvics.hearth.talk.model.RoomKind
import com.danvics.hearth.talk.model.Status
import com.danvics.hearth.talk.model.TalkEvent
import com.danvics.hearth.talk.model.TalkService
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZoneId
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.asSharedFlow

/**
 * The test builds' Talk: the sample chats of the design's mockups
 * (docs/design.md, Hearth Talk; design/talk-samples for the pictures), as
 * a working service. Sends, reactions, pins, mutes, deletes and calls
 * change it as the core would change its store, and tell [events], so
 * the screens, their tests and their screenshots run with no Hearth.
 *
 * Everything is dated from [today] at 09:41 in [zone] (the mockups'
 * clock), so the pictures show the mockups' times. Not thread-safe: the
 * screens call it from the main thread, as they call the core's reads.
 *
 * Weekend trip ([TRIP_ROOM]) is a group that holds one of everything a
 * chat draws: runs of one sender, a reply, a card, a call, each kind of
 * Markdown, a pinned message, over two days.
 *
 * [files] turns a sample's name (person_ada, scene_sunset, sticker_sun)
 * into a file on the device: the app copies them from its assets, the
 * JVM tests read design/talk-samples.
 */
class SampleTalk(
    private val files: (String) -> String?,
    private val zone: ZoneId,
    private val today: LocalDate = LocalDate.of(2026, 12, 3),
    /** Also a chat of this many messages ([LONG_ROOM]), for the scrolling
     *  measurements; 0: none. */
    private val long: Int = 0,
) : TalkService {
    private val flow = MutableSharedFlow<TalkEvent>(extraBufferCapacity = 64)
    override val events: Flow<TalkEvent> = flow.asSharedFlow()

    /** The person signed in. */
    val me = Person(ME, "Tobi Adebayo", "tobi")

    private val rooms = LinkedHashMap<Long, Room>()
    private val messages = HashMap<Long, MutableList<Message>>()
    private val pictures = HashMap<Long, String>()
    /** Each message's file: a sample's name, or a path sent from the device. */
    private val attachments = HashMap<String, String>()
    /** Pinned messages per room: (key, when pinned). */
    private val pinned = HashMap<Long, MutableList<Pair<String, Long>>>()
    /** Members added to a sample chat (beyond its peer). */
    private val extraMembers = HashMap<Long, MutableList<Person>>()
    /** Thread replies per root's key. */
    private val replies = HashMap<String, MutableList<Message>>()
    private var nextKey = 1
    private var nextSeq = 1000L

    init {
        seed()
    }

    override fun keyState() = KeyState.Ready
    override suspend fun open() = KeyState.Ready
    override fun passkeyRequest() = PasskeyRequest("{}")
    override suspend fun unlockWithPasskey(credentialId: String, prfOutput: ByteArray) = KeyState.Ready
    override fun start() = Unit
    override fun stop() = Unit

    override fun rooms(): List<Room> = rooms.values.sortedWith(compareByDescending<Room> { it.pinned }.thenByDescending { it.lastAtMs })
    override fun room(id: Long): Room? = rooms[id]
    override fun searchRooms(rooms: List<Room>, query: String): List<Room> = rooms.filter { it.name.contains(query.trim(), ignoreCase = true) }
    override fun unreadTotal(): Int = rooms.values.filter { !it.muted }.sumOf { it.unread }
    override suspend fun syncRooms() = Unit
    override suspend fun picture(roomId: Long): String? = pictures[roomId]?.let(files)

    override fun messages(roomId: Long, beforeSeq: Long?, limit: Int): List<Message> {
        val all = messages[roomId].orEmpty()
        val before = if (beforeSeq == null) all else all.filter { it.seq in 1 until beforeSeq }
        return before.takeLast(limit)
    }

    override suspend fun syncRoom(roomId: Long) = Unit
    override suspend fun loadOlder(roomId: Long) = false

    override fun sendText(roomId: Long, text: String, replyTo: String?): Message =
        add(roomId, Body.Text(text), quoteOf(roomId, replyTo))

    override fun sendFile(roomId: Long, path: String, mime: String, name: String, width: Int, height: Int, caption: String, replyTo: String?): Message {
        val media = Media(mime, name, java.io.File(path).length(), width, height)
        val body = when {
            mime.startsWith("image/") -> Body.Photo(media, caption)
            mime.startsWith("video/") -> Body.Video(media, caption)
            else -> Body.File(media, caption)
        }
        return add(roomId, body, quoteOf(roomId, replyTo), path)
    }

    override fun sendVoice(roomId: Long, path: String, mime: String, durationMs: Long, waveform: List<Int>): Message =
        add(roomId, Body.Voice(Media(mime, "voice.m4a", java.io.File(path).length(), 0, 0), durationMs, waveform), null, path)

    override fun edit(roomId: Long, key: String, text: String) =
        change(roomId, key) { it.copy(body = Body.Text(text), edited = true) }

    override fun react(roomId: Long, key: String, emoji: String) = change(roomId, key) { m ->
        val mine = m.reactions.firstOrNull { it.mine }
        // One reaction of one's own per message, as the web keeps it.
        var list = m.reactions.mapNotNull { r ->
            if (r.mine) (if (r.count > 1) r.copy(count = r.count - 1, mine = false) else null) else r
        }
        if (mine?.emoji != emoji) {
            val same = list.firstOrNull { it.emoji == emoji }
            list = if (same != null) list.map { if (it.emoji == emoji) it.copy(count = it.count + 1, mine = true) else it }
            else list + Reaction(emoji, 1, true)
        }
        m.copy(reactions = list)
    }

    override fun delete(roomId: Long, key: String, forEveryone: Boolean) {
        val list = messages[roomId] ?: return
        list.removeAll { it.key == key }
        refreshPreview(roomId)
    }

    override fun retry(roomId: Long, key: String) = change(roomId, key) { it.copy(status = Status.Sent) }
    override fun discard(roomId: Long, key: String) = delete(roomId, key, forEveryone = false)

    override suspend fun forward(roomId: Long, key: String, to: List<Long>) {
        val m = messages[roomId]?.firstOrNull { it.key == key } ?: return
        for (r in to) add(r, m.body, null)
    }

    override fun pins(roomId: Long): List<Pinned> =
        pinned[roomId].orEmpty().mapNotNull { (key, at) ->
            messages[roomId]?.firstOrNull { it.key == key && it.body != Body.Deleted }?.let { Pinned(it, me.name, at) }
        }.sortedByDescending { it.pinnedAtMs }

    override suspend fun syncPins(roomId: Long) = Unit

    override suspend fun setMessagePinned(roomId: Long, key: String, on: Boolean) {
        val list = pinned.getOrPut(roomId) { mutableListOf() }
        list.removeAll { it.first == key }
        if (on) list += key to System.currentTimeMillis()
        change(roomId, key) { it.copy(pinned = on) }
    }

    override fun thread(roomId: Long, rootKey: String): List<Message> {
        val root = messages[roomId]?.firstOrNull { it.key == rootKey } ?: return emptyList()
        return listOf(root) + replies[rootKey].orEmpty()
    }

    override suspend fun syncThread(roomId: Long, rootKey: String) = Unit
    override suspend fun markThreadRead(roomId: Long, rootKey: String) = change(roomId, rootKey) { it.copy(threadUnread = 0) }

    override fun sendThreadReply(roomId: Long, rootKey: String, text: String): Message {
        val m = Message(
            key = "local-${nextKey++}", seq = ++nextSeq, roomId = roomId, senderId = ME, senderName = me.name,
            own = true, bot = false, sentAtMs = System.currentTimeMillis(), body = Body.Text(text), replyTo = null,
            reactions = emptyList(), status = Status.Sent, edited = false, canDeleteForEveryone = true,
        )
        val list = replies.getOrPut(rootKey) { mutableListOf() }
        list += m
        change(roomId, rootKey) { it.copy(replies = list.size) }
        return m
    }

    override suspend fun attachment(roomId: Long, key: String): String {
        val m = messages[roomId]?.firstOrNull { it.key == key } ?: error("no message $key")
        // A GIF names GIPHY's address, as the core opens it.
        (m.body as? Body.Gif)?.let { return gifPicture(it.url) }
        return attachments[m.key]?.let { if (it.startsWith("/")) it else files(it) } ?: error("no attachment for $key")
    }

    override fun markRead(roomId: Long) = update(roomId) { it.copy(unread = 0) }
    override suspend fun readVisible(roomId: Long, seq: Long) {
        val later = messages[roomId].orEmpty().count { !it.own && it.seq > seq }
        if (later < (rooms[roomId]?.unread ?: 0)) update(roomId) { it.copy(unread = later) }
    }
    override fun typing(roomId: Long) = Unit
    override suspend fun setPinned(roomId: Long, on: Boolean) = update(roomId) { it.copy(pinned = on) }
    override suspend fun setMuted(roomId: Long, on: Boolean) = update(roomId) { it.copy(muted = on) }

    // --- The composer's picker, link previews and voice notes' words ---------

    private var recentStickers = listOf<PickerSticker>()
    private val transcripts = HashMap<String, String>()

    override suspend fun stickerPicker() = StickerPicker(SAMPLE_PACKS, recentStickers, gifs = true)
    override suspend fun stickerPicture(sticker: PickerSticker, still: Boolean) =
        files(stickerSample(sticker.stickerId)) ?: error("no sample")
    override suspend fun sendSticker(roomId: Long, sticker: PickerSticker): Message {
        recentStickers = listOf(sticker) + recentStickers.filter { it.id != sticker.id }
        return add(roomId, Body.Sticker(Media(sticker.mime, "sticker", 0, sticker.width, sticker.height)), null, stickerSample(sticker.stickerId))
    }
    override fun searchStickers(packs: List<StickerPack>, query: String): List<PickerSticker> {
        val q = query.trim().lowercase()
        return packs.flatMap { p ->
            p.stickers.filter { s ->
                q.isEmpty() || p.title.lowercase().contains(q) || s.emoji.lowercase().contains(q) ||
                    EMOJI_NAMES[s.emoji].orEmpty().lowercase().split(' ').any { it.startsWith(q) }
            }
        }
    }
    override suspend fun gifSearch(stickers: Boolean, query: String) =
        SAMPLE_GIFS.filter { query.isBlank() || it.title.contains(query.trim(), ignoreCase = true) }
    override suspend fun gifPicture(url: String) = files(if ("sample-bars" in url) "gif_bars.webp" else "gif_ball.webp") ?: error("no sample")
    override fun sendGif(roomId: Long, gif: GifItem) = add(roomId, Body.Gif(gif.webp, gif.width, gif.height, gif.title), null)
    override suspend fun xkcd(query: String) =
        SAMPLE_COMICS.filter { it.num.toString() == query.trim() || it.title.contains(query.trim(), ignoreCase = true) }
    override suspend fun sendXkcd(roomId: Long, comic: Comic) =
        add(roomId, Body.Xkcd(Media("image/png", "comic", 0, 740, 400), comic.num.toInt(), comic.title, comic.alt), null, "scene_city")
    /** Any https link previews as the hike's page. */
    override suspend fun linkPreview(text: String): LinkPreviewDraft? {
        val url = text.split(' ').firstOrNull { it.startsWith("https://") } ?: return null
        return LinkPreviewDraft(url, "Kinder Scout", "The Peak District's highest point, 636 m, a moorland plateau.", "Wikipedia", files("scene_mountains"))
    }
    override fun sendText(roomId: Long, text: String, replyTo: String?, preview: LinkPreviewDraft): Message {
        val m = add(roomId, Body.Text(text), quoteOf(roomId, replyTo))
        val card = m.copy(preview = LinkCard(preview.url, preview.title, preview.text, preview.site, preview.picture != null))
        change(roomId, m.key) { card }
        return card
    }
    override suspend fun previewPicture(roomId: Long, key: String) = files("scene_mountains") ?: error("no sample")
    private val played = HashSet<String>()
    override fun voicePlayed(roomId: Long, key: String) = "$roomId/$key" in played
    override fun markVoicePlayed(roomId: Long, key: String) {
        played += "$roomId/$key"
    }
    override fun transcript(roomId: Long, key: String) = transcripts["$roomId/$key"]
    override fun keepTranscript(roomId: Long, key: String, text: String) {
        transcripts["$roomId/$key"] = text
    }

    override fun me() = ME
    override suspend fun members(roomId: Long): List<Member> {
        val r = rooms[roomId] ?: return emptyList()
        val others = extraMembers[roomId] ?: (listOfNotNull(r.peer) + if (r.kind == RoomKind.Group) PEOPLE.take(3) else emptyList()).distinctBy { it.userId }.toMutableList().also { extraMembers[roomId] = it }
        return listOf(Member(ME, me.name, me.username, owner = true, pending = false, guest = false)) +
            others.map { Member(it.userId, it.name, it.username, owner = false, pending = false, guest = false) }
    }

    override suspend fun addMembers(roomId: Long, userIds: List<Long>) {
        val list = extraMembers.getOrPut(roomId) { mutableListOf() }
        for (id in userIds) PEOPLE.firstOrNull { it.userId == id }?.let { p -> if (list.none { it.userId == id }) list += p }
        update(roomId) { it.copy(members = list.size + 1) }
    }

    override suspend fun removeMember(roomId: Long, userId: Long) {
        extraMembers[roomId]?.removeAll { it.userId == userId }
        update(roomId) { it.copy(members = (extraMembers[roomId]?.size ?: 0) + 1) }
    }

    override suspend fun setAbout(roomId: Long, name: String, description: String) = update(roomId) { it.copy(name = name) }
    override suspend fun setPicture(roomId: Long, path: String?, mime: String) {
        if (path == null) pictures.remove(roomId)
        update(roomId) { it.copy(picture = if (path == null) 0 else it.picture + 1) }
    }

    override suspend fun media(roomId: Long, kind: MediaKind, beforeSeq: Long?): List<Message> =
        messages[roomId].orEmpty().filter { m ->
            when (kind) {
                MediaKind.Media -> m.body is Body.Photo || m.body is Body.Video
                MediaKind.File -> m.body is Body.File
                MediaKind.Voice -> m.body is Body.Voice
            }
        }.asReversed()

    override fun find(roomId: Long, query: String): List<Message> {
        val q = query.trim()
        if (q.isEmpty()) return emptyList()
        return messages[roomId].orEmpty().filter { (it.body as? Body.Text)?.text?.contains(q, ignoreCase = true) == true }.asReversed()
    }

    override suspend fun draftReply(roomId: Long, key: String) = "Sounds good, see you then."
    override suspend fun leave(roomId: Long) {
        if (rooms[roomId]?.kind != RoomKind.Group) error("Only a group can be left")
        rooms.remove(roomId)
        messages.remove(roomId)
        flow.tryEmit(TalkEvent.RoomsChanged)
    }

    override suspend fun deleteChat(roomId: Long, forEveryone: Boolean) {
        if (forEveryone && rooms[roomId]?.owner != true) error("Only the chat's owner can do that")
        rooms.remove(roomId)
        messages.remove(roomId)
        flow.tryEmit(TalkEvent.RoomsChanged)
    }

    override suspend fun people(query: String): List<Person> =
        PEOPLE.filter { it.name.contains(query.trim(), ignoreCase = true) }

    // The samples make no new direct chats, so the kind asked is not used.
    override suspend fun openDirect(userId: Long, standard: Boolean): Long =
        rooms.values.firstOrNull { it.peer?.userId == userId }?.id ?: error("no sample chat with $userId")

    override suspend fun savedMessages(): Long {
        rooms.values.firstOrNull { it.kind == RoomKind.Own }?.let { return it.id }
        val id = (rooms.keys.maxOrNull() ?: 0) + 1
        rooms[id] = room(id, RoomKind.Own, "Saved Messages", null, null, null, at(today, 9, 41), members = 1, standard = false)
        flow.tryEmit(TalkEvent.RoomsChanged)
        return id
    }

    override suspend fun createGroup(name: String, userIds: List<Long>, standard: Boolean): Long {
        val id = (rooms.keys.maxOrNull() ?: 0) + 1
        rooms[id] = room(id, RoomKind.Group, name, null, null, null, at(today, 9, 41), members = userIds.size + 1, standard = standard)
        flow.tryEmit(TalkEvent.RoomsChanged)
        return id
    }

    /** A LiveKit of the test's own for the sample calls (ShareScreenTest). */
    var callUrl = SAMPLE_CALL_URL
    var callToken = "sample"

    override suspend fun startCall(roomId: Long, video: Boolean): CallJoin {
        val callId = 7000 + roomId
        update(roomId) { it.copy(call = Call(callId, video, ME, listOf(ME), active = true)) }
        return CallJoin(callId, roomId, callUrl, callToken, ByteArray(32), 0, video)
    }

    override suspend fun joinCall(roomId: Long, callId: Long): CallJoin =
        CallJoin(callId, roomId, callUrl, callToken, ByteArray(32), 0, rooms[roomId]?.call?.video ?: false)

    override suspend fun declineCall(roomId: Long, callId: Long) = update(roomId) { it.copy(call = null) }

    override suspend fun registerPush(token: String) = Unit

    /** The breakout room a sample call places this person in (0: never
     *  split): the UI tests' launch sets it (Samples.BREAKOUT), and tests. */
    var breakoutRoom = 0

    /** Whether Hearth lets this person end a sample call for everyone (a
     *  sample call's person hosts it, as its starter would). */
    var mayEndCalls = true

    override suspend fun breakouts(roomId: Long, callId: Long) =
        if (breakoutRoom == 0) CallBreakouts(false, 0, null, host = mayEndCalls)
        else CallBreakouts(true, breakoutRoom, System.currentTimeMillis() + 300_000, host = mayEndCalls)

    override suspend fun endCall(roomId: Long, callId: Long): Boolean {
        if (!mayEndCalls) return false
        leftCall(callId)
        return true
    }

    override suspend fun breakoutJoin(roomId: Long, callId: Long, room: Int) = "$SAMPLE_CALL_URL-r$room" to "sample"

    /** The board's card in the chat, once: a later Save goes over it. */
    override suspend fun saveBoard(roomId: Long, board: com.danvics.hearth.core.CallBoard, picture: String, saved: String?): String {
        check(java.io.File(picture).length() > 0) { "no picture of the board" }
        if (saved == null) add(roomId, Body.Card("sketch", "Whiteboard", "12 KB", "/files/id/77"), null)
        return "/Talk/Whiteboard.excalidraw.png"
    }

    override fun leftCall(callId: Long) {
        rooms.values.firstOrNull { it.call?.id == callId }?.let { r -> update(r.id) { it.copy(call = null) } }
    }

    override suspend fun hangUpCall(callId: Long) = leftCall(callId)

    /** Someone calls (the call flows' incoming call). */
    fun ring(roomId: Long, video: Boolean) {
        val r = rooms[roomId] ?: return
        val caller = r.peer ?: return
        flow.tryEmit(TalkEvent.CallIncoming(com.danvics.hearth.talk.model.CallInvite(7000 + roomId, roomId, caller.userId, caller.name, video)))
    }

    // --- Changing the samples --------------------------------------------

    private fun add(roomId: Long, body: Body, quote: Quote?, file: String? = null): Message {
        val m = Message(
            key = "local-${nextKey++}", seq = ++nextSeq, roomId = roomId, senderId = ME, senderName = me.name,
            own = true, bot = false, sentAtMs = System.currentTimeMillis(), body = body, replyTo = quote,
            reactions = emptyList(), status = Status.Sent, edited = false, canDeleteForEveryone = true,
        )
        messages.getOrPut(roomId) { mutableListOf() } += m
        file?.let { attachments[m.key] = it }
        refreshPreview(roomId)
        return m
    }

    private fun quoteOf(roomId: Long, key: String?): Quote? {
        val m = messages[roomId]?.firstOrNull { it.key == key } ?: return null
        return Quote(m.seq, m.senderName, previewText(m.body))
    }

    private fun change(roomId: Long, key: String, how: (Message) -> Message) {
        val list = messages[roomId] ?: return
        val i = list.indexOfFirst { it.key == key }
        if (i < 0) return
        list[i] = how(list[i])
        refreshPreview(roomId)
    }

    // Messages to send later, kept here as Hearth would keep them.
    private val later = mutableListOf<Pair<Long, Later>>()
    private var nextLater = 1L

    private fun laterCount(roomId: Long) = update(roomId) { r -> r.copy(scheduled = later.count { it.first == roomId }) }

    override suspend fun schedule(roomId: Long, text: String, atMs: Long, thread: Long): Later {
        val l = Later(nextLater++, atMs, false, text, thread)
        later += roomId to l
        laterCount(roomId)
        return l
    }

    override suspend fun timeZone() = ""

    override suspend fun scheduled(roomId: Long) = later.filter { it.first == roomId }.map { it.second }.sortedBy { it.atMs }

    override suspend fun editLater(roomId: Long, id: Long, text: String?, atMs: Long?) {
        val i = later.indexOfFirst { it.first == roomId && it.second.id == id }.takeIf { it >= 0 } ?: error("That message is gone")
        val l = later[i].second
        later[i] = roomId to l.copy(text = text ?: l.text, atMs = atMs ?: l.atMs)
        laterCount(roomId)
    }

    override suspend fun sendLaterNow(roomId: Long, id: Long) {
        val l = later.firstOrNull { it.first == roomId && it.second.id == id }?.second ?: error("That message is gone")
        later.removeAll { it.second.id == id }
        sendText(roomId, l.text, null)
        laterCount(roomId)
    }

    override suspend fun deleteLater(roomId: Long, id: Long) {
        later.removeAll { it.first == roomId && it.second.id == id }
        laterCount(roomId)
    }

    private fun update(roomId: Long, how: (Room) -> Room) {
        rooms[roomId] = how(rooms[roomId] ?: return)
        flow.tryEmit(TalkEvent.RoomsChanged)
        flow.tryEmit(TalkEvent.RoomChanged(roomId))
    }

    /** The row's preview follows the newest message, as the core's does. */
    private fun refreshPreview(roomId: Long) = update(roomId) { r ->
        val last = messages[roomId]?.lastOrNull() ?: return@update r.copy(last = null)
        r.copy(
            last = Preview(if (r.kind == RoomKind.Group && !last.own) last.senderName else null, last.own, kindOf(last.body), previewText(last.body), (last.body as? Body.Voice)?.durationMs ?: 0, last.status),
            lastAtMs = maxOf(r.lastAtMs, last.sentAtMs),
        )
    }

    // --- The samples (the mockups' data.mjs) --------------------------------

    private fun at(day: LocalDate, h: Int, m: Int): Long = day.atTime(LocalTime.of(h, m)).atZone(zone).toInstant().toEpochMilli()

    private fun room(
        id: Long, kind: RoomKind, name: String, picture: String?, peer: Person?, last: Preview?, lastAt: Long,
        unread: Int = 0, pinned: Boolean = false, muted: Boolean = false, typing: List<String> = emptyList(), online: Boolean = false,
        members: Int = 2, standard: Boolean = false,
    ): Room {
        picture?.let { pictures[id] = it }
        return Room(id, kind, name, if (picture != null) 1L else 0L, peer, last, lastAt, unread, pinned, muted, typing, online, null, members, standard)
    }

    private fun preview(kind: Kind, text: String, sender: String? = null, own: Boolean = false, status: Status = Status.Read, durationMs: Long = 0) =
        Preview(sender, own, kind, text, durationMs, status)

    private fun seed() {
        val yesterday = today.minusDays(1)
        listOf(
            room(1, RoomKind.Group, "Family", "scene_park", null, preview(Kind.Text, "Sunday lunch at ours, 1pm 🍲", "Mum"), at(today, 9, 41), unread = 3, pinned = true, members = 6),
            room(2, RoomKind.Direct, "Ada Okafor", "person_ada", ADA, preview(Kind.Text, "See you at 6 then", own = true, status = Status.Sent), at(today, 9, 38), pinned = true, online = true),
            room(3, RoomKind.Group, "Design team", null, null, preview(Kind.Photo, "Photo", "Tunde"), at(today, 9, 20), unread = 12, pinned = true, muted = true, members = 5),
            room(4, RoomKind.Direct, "Grace Bello", "person_grace", PEOPLE[1], preview(Kind.Voice, "", durationMs = 42_000), at(today, 8, 55), unread = 1),
            room(5, RoomKind.Direct, "Sam Adeyemi", null, PEOPLE[2], preview(Kind.Text, "Are you coming on Thursday?"), at(today, 8, 31), typing = listOf("Sam"), online = true),
            room(6, RoomKind.Direct, "Ngozi Eze", "person_ngozi", PEOPLE[3], preview(Kind.Text, "Thanks, I'll bring the speaker", own = true, status = Status.Read), at(yesterday, 18, 2)),
            room(7, RoomKind.Group, "Five-a-side", "scene_football", null, preview(Kind.Text, "Pitch booked for Thursday 7pm", "Sam"), at(yesterday, 16, 40), muted = true, members = 10),
            room(8, RoomKind.Direct, "Chidi Obi", null, PEOPLE[4], preview(Kind.Sticker, "Sticker"), at(LocalDate.of(2026, 12, 1), 14, 10)),
            room(9, RoomKind.Direct, "Bisi Lawal", null, PEOPLE[5], preview(Kind.File, "Holiday budget.xlsx"), at(LocalDate.of(2026, 11, 30), 11, 25)),
            room(10, RoomKind.Direct, "Tunde Bakare", "person_tunde", PEOPLE[6], preview(Kind.Text, "Ok, I’ll call you later", own = true, status = Status.Read), at(LocalDate.of(2026, 11, 28), 19, 5)),
            room(TRIP_ROOM, RoomKind.Group, "Weekend trip", null, null, preview(Kind.Text, TRIP_LAST, own = true, status = Status.Sent), at(today.minusDays(2), 8, 23), members = 4),
        ).forEach { rooms[it.id] = it }
        seedTrip()
        if (long > 0) seedLong(long)

        // The open chat of the mockups: Ada.
        var seq = 100L
        fun msg(day: LocalDate, h: Int, m: Int, own: Boolean, body: Body, status: Status = Status.Read, reply: Quote? = null, reactions: List<Reaction> = emptyList()) =
            Message("ada-${++seq}", seq, 2, if (own) ME else ADA.userId, if (own) me.name else ADA.name, own, false, at(day, h, m), body, reply, reactions, status, false, own)
        val sunset = Media("image/png", "Lekki.png", 0, 640, 640)
        messages[2] = mutableListOf(
            msg(yesterday, 21, 14, false, Body.Text("Did you get the photos from Saturday?")),
            msg(yesterday, 21, 15, true, Body.Text("Not yet! Send them over 🙌")),
            msg(yesterday, 21, 20, false, Body.Photo(sunset, "Lekki at sunset")),
            msg(today, 9, 5, true, Body.Text("Beautiful! We should go back before Christmas"), reply = Quote(103, ADA.name, "Lekki at sunset"), reactions = listOf(Reaction("❤️", 1, false))),
            msg(today, 9, 7, false, Body.Voice(Media("audio/mp4", "voice.m4a", 0, 0, 0), 23_000, WAVEFORM)),
            msg(today, 9, 7, false, Body.Sticker(Media("image/png", "sticker.png", 0, 384, 384))),
            msg(today, 9, 36, true, Body.Text("I’ll bring the cool box")),
            msg(today, 9, 38, true, Body.Text("See you at 6 then"), status = Status.Sent),
        )
        // A GIF, a message forwarded from elsewhere and a link with the
        // preview its sender's device made, after the sticker.
        messages[2]!!.addAll(6, listOf(
            Message("ada-gif", 201, 2, ADA.userId, ADA.name, false, false, at(today, 9, 20),
                Body.Gif("https://media.giphy.com/media/sample-ball/200.webp", 270, 200, "Bouncing ball"), null, emptyList(), Status.Read, false, false),
            Message("ada-fwd", 202, 2, ADA.userId, ADA.name, false, false, at(today, 9, 21),
                Body.Text("Edale car park fills by 9:30 on Saturdays."), null, emptyList(), Status.Read, false, false, forwardedFrom = "Peak Rangers"),
            Message("ada-link", 203, 2, ADA.userId, ADA.name, false, false, at(today, 9, 22),
                Body.Text("https://en.wikipedia.org/wiki/Kinder_Scout"), null, emptyList(), Status.Read, false, false,
                preview = LinkCard("https://en.wikipedia.org/wiki/Kinder_Scout", "Kinder Scout",
                    "The Peak District's highest point, 636 m, a moorland plateau.", "Wikipedia", hasPicture = true)),
        ))
        // Grace's two voice notes back to back: a run that plays on.
        messages[4] = mutableListOf(
            Message("grace-1", 1, 4, PEOPLE[1].userId, PEOPLE[1].name, false, false, at(today, 8, 54),
                Body.Voice(Media("audio/mp4", "voice.m4a", 0, 0, 0), 2_000, WAVEFORM), null, emptyList(), Status.Read, false, false),
            Message("grace-2", 2, 4, PEOPLE[1].userId, PEOPLE[1].name, false, false, at(today, 8, 55),
                Body.Voice(Media("audio/mp4", "voice.m4a", 0, 0, 0), 2_000, WAVEFORM), null, emptyList(), Status.Read, false, false),
        )
        attachments["grace-1"] = "voice_sample.wav"
        attachments["grace-2"] = "voice_sample.wav"
        attachments["ada-103"] = "scene_sunset"
        attachments["ada-105"] = "voice_sample.wav"
        attachments["ada-106"] = "sticker_sun"

        // The Design team's chat holds links as people send them (a short
        // one, a tracking link of over 300 characters, one inside a
        // sentence, mail and telephone, names with underscores, a long
        // word with no break).
        val tunde = PEOPLE[6]
        listOf(
            false to "https://example.com/guide",
            true to LONG_LINK,
            false to "The notes are at https://example.com/wiki/Trip_(2026)?tab=plan&day=2, have a look.",
            true to "Write to mailto:ada@example.com or see www.example.org/contact.",
            false to "Rename trip_plan_final_v2.txt to trip_plan.txt, not __draft__",
            true to "0123456789abcdef".repeat(8),
            false to "Call tel:+234-800-555-0100",
        ).forEachIndexed { i, (own, text) ->
            messages.getOrPut(LINKS_ROOM) { mutableListOf() } += Message(
                "link-${i + 1}", i + 1L, LINKS_ROOM, if (own) ME else tunde.userId, if (own) me.name else tunde.name, own, false,
                at(today, 9, 10 + i), Body.Text(text), null, emptyList(), Status.Read, false, own,
            )
        }
    }

    /** Weekend trip: Grace's two messages (one run), Sam's reply, one's
     *  own card and words (one run), Tunde's call; the next day the plan
     *  (pinned), a quote with a link, a table, code, one's own last two. */
    private fun seedTrip() {
        val (grace, sam, tunde) = Triple(PEOPLE[1], PEOPLE[2], PEOPLE[6])
        val (first, second) = today.minusDays(3) to today.minusDays(2)
        var seq = 0L
        fun msg(from: Person, day: LocalDate, h: Int, m: Int, body: Body, status: Status = Status.Read, reply: Quote? = null): Message {
            val own = from.userId == ME
            return Message("trip-${++seq}", seq, TRIP_ROOM, from.userId, from.name, own, false, at(day, h, m), body, reply, emptyList(), status, false, own)
        }
        messages[TRIP_ROOM] = mutableListOf(
            msg(grace, first, 18, 2, Body.Text("Who is driving on Saturday?")),
            msg(grace, first, 18, 2, Body.Text("We need **two cars** for the seven of us.")),
            msg(sam, first, 18, 5, Body.Text("I can take four."), reply = Quote(1, grace.name, "Who is driving on Saturday?")),
            msg(me, first, 18, 6, Body.Card("file", "Trip budget.xlsx", "Files · shared with Weekend trip", "/files/42")),
            msg(me, first, 18, 7, Body.Text("The budget so far, add what you spend.")),
            msg(tunde, first, 18, 20, Body.Call(video = false)),
            msg(tunde, second, 8, 10, Body.Text(TRIP_PLAN)),
            msg(me, second, 8, 12, Body.Text("> Leave at 7:30\n\nToo early for me. The road works are on https://example.org/roads/a1_(north), have a look.")),
            msg(grace, second, 8, 15, Body.Text("| Car | Driver | Seats |\n|:--|:--|--:|\n| Blue | Sam | 4 |\n| Grey | Tunde | 3 |")),
            msg(sam, second, 8, 20, Body.Text("For the sheet:\n```\n=SUM(B2:B8) / COUNT(B2:B8)\n```\nPaste it in `C9`.")),
            msg(me, second, 8, 22, Body.Text("Perfect, thanks!")),
            msg(me, second, 8, 23, Body.Text(TRIP_LAST), status = Status.Sent),
        )
        pinned[TRIP_ROOM] = mutableListOf("trip-7" to at(second, 8, 30))
        messages[TRIP_ROOM]?.replaceAll { if (it.key == "trip-7") it.copy(pinned = true) else it }
    }

    /** A chat of [count] messages with one person, three minutes apart:
     *  runs of one to three, words of every length, now and then a reply,
     *  a list or code, so its rows are as uneven as a real chat's. */
    private fun seedLong(count: Int) {
        val other = Person(41, "Kemi Alabi", "kemi")
        val base = at(today, 9, 41) - count * 180_000L
        val words = listOf(
            "Yes", "On my way", "Did the parcel come? The tracking page says it was left with a neighbour this morning.",
            "Call me when you are free", "That works for me, let us say half past four outside the main gate, and bring the forms.",
            "Thanks!", "I will check and tell you tonight",
        )
        val list = ArrayList<Message>(count)
        for (n in 0 until count) {
            val own = (n / 3 + n / 7) % 2 == 0
            val text = when (n % 40) {
                13 -> "To bring:\n- **water**\n- the *blue* folder\n- chargers"
                27 -> "Run this:\n```\nrsync -a notes/ backup/notes/\n```"
                else -> "${words[n % words.size]} ($n)"
            }
            val reply = if (n % 25 == 24) Quote(n.toLong(), if (own) other.name else me.name, "${words[(n - 1) % words.size]} (${n - 1})") else null
            list += Message(
                "long-$n", n + 1L, LONG_ROOM, if (own) ME else other.userId, if (own) me.name else other.name, own, false,
                base + n * 180_000L, Body.Text(text), reply, emptyList(), Status.Read, false, own,
            )
        }
        messages[LONG_ROOM] = list
        val last = list.last()
        rooms[LONG_ROOM] = room(LONG_ROOM, RoomKind.Direct, other.name, null, other, preview(Kind.Text, previewText(last.body), own = last.own), last.sentAtMs)
    }

    companion object {
        /** The sample picker: a pack of the samples' stickers (the wave
         *  moves) and an admin's pack of one; GIFs on with two moving ones. */
        val SAMPLE_PACKS = listOf(
            StickerPack(12, "Sunny days", listOf(
                PickerSticker(301, 12, "☀️", 384, 384, mime = "image/png"),
                PickerSticker(302, 12, "👋", animated = true),
                PickerSticker(303, 12, "❤️"),
            )),
            StickerPack(5, "Team", listOf(PickerSticker(9, 5, "Love", sealed = true))),
        )
        val SAMPLE_GIFS = listOf(
            GifItem("gif", "sample-bars", "Dancing bars", "https://media.giphy.com/media/sample-bars/200.webp", 356, 200, "",
                "https://media.giphy.com/media/sample-bars/100.webp"),
            GifItem("gif", "sample-ball", "Bouncing ball", "https://media.giphy.com/media/sample-ball/200.webp", 270, 200, "",
                "https://media.giphy.com/media/sample-ball/100.webp"),
        )
        val SAMPLE_COMICS = listOf(Comic(1, "Sample comic", "A comic of the samples"), Comic(2, "Another sample", "Its alt text"))
        /** The samples' emoji in words, as the system's names give them. */
        val EMOJI_NAMES = mapOf("☀️" to "BLACK SUN WITH RAYS", "👋" to "WAVING HAND SIGN", "❤️" to "HEAVY BLACK HEART")

        /** A sample sticker's picture file. */
        fun stickerSample(id: Long) = when (id) {
            302L -> "sticker_wave.webp"
            303L, 9L -> "sticker_heart.webp"
            else -> "sticker_sun"
        }

        /** The person signed in. */
        const val ME = 1L
        /** The group that holds one of everything a chat draws. */
        const val TRIP_ROOM = 11L
        /** Its pinned message: a heading, a numbered list, struck words, tasks. */
        const val TRIP_PLAN = "## Plan\n1. Leave at *7:30*\n2. Breakfast in ~~Ibadan~~ Abeokuta\n3. There by **noon**\n\n- [x] Fuel\n- [ ] Snacks"
        /** Its last message: long enough for two lines of the chat list. */
        const val TRIP_LAST = "See you all on Saturday. I will bring the cool box, the speaker and the big umbrella."
        /** The long chat ([long]). */
        const val LONG_ROOM = 40L
        /** The call address the sample calls give (CallScreen shows the
         *  sample video stills instead of LiveKit for it). */
        const val SAMPLE_CALL_URL = "sample:"
        /** The chat that holds the sample links (Design team). */
        const val LINKS_ROOM = 3L
        /** A tracking link of over 300 characters, as newsletters send them. */
        val LONG_LINK = "https://shop.example.com/track/click?utm_source=newsletter&utm_medium=email&utm_campaign=december&recipient=" +
            "4f9a1c7e2b".repeat(18) + "&redirect=https%3A%2F%2Fexample.com%2Foffers%2Fwinter&sig=9f8e7d6c5b4a"

        private val ADA = Person(2, "Ada Okafor", "ada")
        private val PEOPLE = listOf(
            ADA, Person(3, "Grace Bello", "grace"), Person(4, "Sam Adeyemi", "sam"), Person(5, "Ngozi Eze", "ngozi"),
            Person(6, "Chidi Obi", "chidi"), Person(7, "Bisi Lawal", "bisi"), Person(8, "Tunde Bakare", "tunde"),
        )

        /** The voice note's 48 bars: the mockups' waveform(), 0 to 255. */
        val WAVEFORM: List<Int> = run {
            var x = 7
            List(48) { i ->
                x = (x * 9301 + 49297) % 233280
                val r = x / 233280.0
                val env = 0.35 + 0.65 * Math.sin(Math.PI * (i + 1) / 49.0)
                (255 * (env * (0.45 + r * 0.75)).coerceIn(0.14, 1.0)).toInt()
            }
        }

        /** A message's one line in the list (as the core writes it). */
        fun previewText(b: Body): String = when (b) {
            is Body.Text -> b.text
            is Body.Photo -> b.caption.ifEmpty { "Photo" }
            is Body.Video -> b.caption.ifEmpty { "Video" }
            is Body.File -> b.media.name
            is Body.Voice -> ""
            is Body.Sticker -> "Sticker"
            is Body.Gif -> "GIF"
            is Body.Xkcd -> b.title
            is Body.Card -> b.title
            is Body.Call -> if (b.video) "Video call" else "Call"
            is Body.Notice -> b.text
            is Body.Poll -> b.question
            Body.Deleted -> "Deleted"
            Body.Waiting, Body.Unreadable -> ""
        }

        fun kindOf(b: Body): Kind = when (b) {
            is Body.Text -> Kind.Text
            is Body.Photo -> Kind.Photo
            is Body.Video -> Kind.Video
            is Body.File -> Kind.File
            is Body.Voice -> Kind.Voice
            is Body.Sticker -> Kind.Sticker
            is Body.Gif -> Kind.Gif
            is Body.Xkcd -> Kind.Xkcd
            is Body.Card -> Kind.Card
            is Body.Call -> Kind.Call
            is Body.Notice -> Kind.Notice
            is Body.Poll -> Kind.Poll
            Body.Deleted -> Kind.Deleted
            Body.Waiting -> Kind.Waiting
            Body.Unreadable -> Kind.Unreadable
        }
    }
}
