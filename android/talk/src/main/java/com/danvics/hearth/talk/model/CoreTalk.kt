package com.danvics.hearth.talk.model

import android.util.Log
import com.danvics.hearth.core.CallInvite as CoreInvite
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.TalkBody
import com.danvics.hearth.core.TalkCall
import com.danvics.hearth.core.TalkInterface
import com.danvics.hearth.core.TalkKeyState
import com.danvics.hearth.core.TalkKind
import com.danvics.hearth.core.TalkMedia
import com.danvics.hearth.core.TalkMediaKind
import com.danvics.hearth.core.TalkMessage
import com.danvics.hearth.core.TalkObserver
import com.danvics.hearth.core.TalkPerson
import com.danvics.hearth.core.TalkPreview
import com.danvics.hearth.core.TalkLater
import com.danvics.hearth.core.TalkRoom
import com.danvics.hearth.core.TalkRoomKind
import com.danvics.hearth.core.TalkStatus
import com.danvics.hearth.core.TalkComic
import com.danvics.hearth.core.TalkEmojiNames
import com.danvics.hearth.core.TalkGif
import com.danvics.hearth.core.TalkGifKind
import com.danvics.hearth.core.TalkLinkPreview
import com.danvics.hearth.core.TalkPackState
import com.danvics.hearth.core.TalkSticker
import com.danvics.hearth.core.TalkStickerPack
import com.danvics.hearth.core.talkMatchRoomNames
import com.danvics.hearth.core.talkSearchStickers
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.launch

/**
 * Talk over the core (docs/plans/talk-core.md, section 7): the core's
 * Talk object in the app's types, its observer as [events]. The core does
 * the crypto, the store and the network; this only translates. A read
 * the store cannot answer (a broken store) reads as nothing, logged: the
 * screens show what there is. Typing and the list's Mark read action
 * use this object's scope. A chat owns its visible receipt and retries.
 */
class CoreTalk private constructor(private val talk: TalkInterface, private val flow: MutableSharedFlow<TalkEvent>) : TalkService {
    override val events: Flow<TalkEvent> = flow.asSharedFlow()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    companion object {
        private const val TAG = "talk.core"

        /** The signed-in account's Talk; throws SignedOut without one. */
        fun of(hearth: HearthInterface): CoreTalk {
            val flow = MutableSharedFlow<TalkEvent>(extraBufferCapacity = 256)
            return CoreTalk(hearth.talk(Observer(flow)), flow)
        }

        private fun <T> read(what: String, fallback: T, block: () -> T): T = try {
            block()
        } catch (e: CoreException) {
            Log.w(TAG, what, e)
            fallback
        }
    }

    /** The core's observer as events (called from the core's threads). */
    private class Observer(private val flow: MutableSharedFlow<TalkEvent>) : TalkObserver {
        override fun streamResumed() { flow.tryEmit(TalkEvent.StreamResumed) }
        override fun roomsChanged() { flow.tryEmit(TalkEvent.RoomsChanged) }
        override fun roomChanged(roomId: Long) { flow.tryEmit(TalkEvent.RoomChanged(roomId)) }
        override fun typing(roomId: Long, names: List<String>) { flow.tryEmit(TalkEvent.Typing(roomId, names)) }
        override fun callIncoming(invite: CoreInvite) {
            flow.tryEmit(TalkEvent.CallIncoming(CallInvite(invite.callId, invite.roomId, invite.callerId, invite.callerName, invite.video)))
        }
        override fun callChanged(roomId: Long, callId: Long, active: Boolean) { flow.tryEmit(TalkEvent.CallChanged(roomId, callId, active)) }
        override fun ringStopped(roomId: Long, callId: Long) { flow.tryEmit(TalkEvent.RingStopped(roomId, callId)) }
        override fun callKey(callId: Long, key: ByteArray, keyIndex: UInt) { flow.tryEmit(TalkEvent.CallKey(callId, key, keyIndex.toInt())) }
        override fun keyState(state: TalkKeyState) { flow.tryEmit(TalkEvent.KeyChanged(state.app())) }
    }

    override fun keyState() = talk.keyState().app()
    override suspend fun open() = talk.open().app()
    override fun passkeyRequest() = PasskeyRequest(talk.passkeyRequest().requestJson)
    override suspend fun unlockWithPasskey(credentialId: String, prfOutput: ByteArray) = talk.unlockWithPasskey(credentialId, prfOutput).app()
    override fun start() = talk.start()
    override fun stop() = talk.stop()

    override fun rooms() = read("rooms", emptyList()) { talk.rooms().map { it.app() } }
    override fun listRequestedMs() = talk.listRequestedMs()
    override fun room(id: Long) = read("room", null) { talk.room(id)?.app() }
    override fun searchRooms(rooms: List<Room>, query: String): List<Room> {
        val matched = talkMatchRoomNames(rooms.map { it.name }, query)
        return rooms.filterIndexed { index, _ -> matched[index] }
    }
    override fun unreadTotal() = read("unread", 0) { talk.unreadTotal().toInt() }
    override suspend fun syncRooms() = talk.syncRooms()
    override suspend fun picture(roomId: Long) = talk.picture(roomId)

    override fun messages(roomId: Long, beforeSeq: Long?, limit: Int) =
        read("messages", emptyList()) { talk.messages(roomId, beforeSeq, limit.toUInt()).map { it.app() } }
    override suspend fun syncRoom(roomId: Long) = talk.syncRoom(roomId)
    override suspend fun loadOlder(roomId: Long) = talk.loadOlder(roomId)
    override fun sendText(roomId: Long, text: String, replyTo: String?) = talk.sendText(roomId, text, replyTo).app()
    override fun sendFile(roomId: Long, path: String, mime: String, name: String, width: Int, height: Int, caption: String, replyTo: String?) =
        talk.sendFile(roomId, path, mime, name, width.toUInt(), height.toUInt(), caption, replyTo).app()
    override fun sendVoice(roomId: Long, path: String, mime: String, durationMs: Long, waveform: List<Int>) =
        talk.sendVoice(roomId, path, mime, durationMs, ByteArray(waveform.size) { waveform[it].coerceIn(0, 255).toByte() }).app()
    override fun edit(roomId: Long, key: String, text: String) = talk.edit(roomId, key, text)
    override fun react(roomId: Long, key: String, emoji: String) = talk.react(roomId, key, emoji)
    override fun delete(roomId: Long, key: String, forEveryone: Boolean) = talk.delete(roomId, key, forEveryone)
    override fun retry(roomId: Long, key: String) = talk.retry(roomId, key)
    override fun discard(roomId: Long, key: String) = talk.discard(roomId, key)
    override suspend fun forward(roomId: Long, key: String, to: List<Long>) = talk.forward(roomId, key, to)
    override suspend fun attachment(roomId: Long, key: String) = talk.attachment(roomId, key)

    override fun pins(roomId: Long) = read("pins", emptyList()) {
        talk.pins(roomId).map { Pinned(it.message.app(), it.pinnedBy, it.pinnedAtMs) }
    }
    override suspend fun syncPins(roomId: Long) = talk.syncPins(roomId)
    override suspend fun setMessagePinned(roomId: Long, key: String, on: Boolean) = talk.setMessagePinned(roomId, key, on)

    override fun thread(roomId: Long, rootKey: String) = read("thread", emptyList()) { talk.thread(roomId, rootKey).map { it.app() } }
    override suspend fun syncThread(roomId: Long, rootKey: String) = talk.syncThread(roomId, rootKey)
    override suspend fun markThreadRead(roomId: Long, rootKey: String) = talk.markThreadRead(roomId, rootKey)
    override fun sendThreadReply(roomId: Long, rootKey: String, text: String) = talk.sendThreadReply(roomId, rootKey, text).app()

    override fun markRead(roomId: Long) {
        scope.launch { runCatching { talk.markRead(roomId) }.onFailure { Log.w(TAG, "markRead", it) } }
    }
    override suspend fun readVisible(roomId: Long, seq: Long) = talk.readVisible(roomId, seq)
    override fun typing(roomId: Long) {
        scope.launch { runCatching { talk.typing(roomId) } }
    }
    override suspend fun setPinned(roomId: Long, on: Boolean) = talk.setPinned(roomId, on)
    override suspend fun setMuted(roomId: Long, on: Boolean) = talk.setMuted(roomId, on)

    override fun me() = talk.me()
    override suspend fun members(roomId: Long) = talk.members(roomId).map { Member(it.userId, it.name, it.username, it.owner, it.pending, it.guest) }
    override suspend fun addMembers(roomId: Long, userIds: List<Long>) = talk.addMembers(roomId, userIds)
    override suspend fun removeMember(roomId: Long, userId: Long) = talk.removeMember(roomId, userId)
    override suspend fun setAbout(roomId: Long, name: String, description: String) = talk.setAbout(roomId, name, description)
    override suspend fun setPicture(roomId: Long, path: String?, mime: String) = talk.setPicture(roomId, path, mime)
    override suspend fun media(roomId: Long, kind: MediaKind, beforeSeq: Long?) = talk.media(
        roomId, when (kind) { MediaKind.Media -> TalkMediaKind.MEDIA; MediaKind.File -> TalkMediaKind.FILE; MediaKind.Voice -> TalkMediaKind.VOICE }, beforeSeq,
    ).map { it.app() }
    override fun find(roomId: Long, query: String) = read("find", emptyList()) { talk.find(roomId, query).map { it.app() } }
    override suspend fun draftReply(roomId: Long, key: String) = talk.draftReply(roomId, key)
    override suspend fun schedule(roomId: Long, text: String, atMs: Long, thread: Long) = talk.schedule(roomId, text, atMs, thread).app()
    override suspend fun timeZone() = talk.timeZone()
    override suspend fun scheduled(roomId: Long) = talk.scheduled(roomId).map { it.app() }
    override suspend fun editLater(roomId: Long, id: Long, text: String?, atMs: Long?) = talk.editLater(roomId, id, text, atMs)
    override suspend fun sendLaterNow(roomId: Long, id: Long) = talk.sendLaterNow(roomId, id)
    override suspend fun deleteLater(roomId: Long, id: Long) = talk.deleteLater(roomId, id)
    override suspend fun leave(roomId: Long) = talk.leave(roomId)
    override suspend fun deleteChat(roomId: Long, forEveryone: Boolean) = talk.deleteChat(roomId, forEveryone)

    override suspend fun people(query: String) = talk.people(query).map { it.app() }
    override suspend fun savedMessages() = talk.savedMessages()
    override suspend fun openDirect(userId: Long, standard: Boolean) = talk.openDirect(userId, standard)
    override suspend fun createGroup(name: String, userIds: List<Long>, standard: Boolean) =
        talk.createGroup(name, userIds, standard)

    override suspend fun startCall(roomId: Long, video: Boolean) = talk.startCall(roomId, video).app()
    override suspend fun joinCall(roomId: Long, callId: Long) = talk.joinCall(roomId, callId).app()
    override suspend fun declineCall(roomId: Long, callId: Long) = talk.declineCall(roomId, callId)
    override fun leftCall(callId: Long) = talk.leftCall(callId)
    override suspend fun hangUpCall(callId: Long) = talk.hangUpCall(callId)
    override suspend fun breakouts(roomId: Long, callId: Long) =
        talk.breakouts(roomId, callId).let { CallBreakouts(it.open, it.room.toInt(), it.endsAtMs, it.host) }
    override suspend fun endCall(roomId: Long, callId: Long) = talk.endCall(roomId, callId)
    override suspend fun breakoutJoin(roomId: Long, callId: Long, room: Int) =
        talk.breakoutJoin(roomId, callId, room.toUInt()).let { it.url to it.token }
    override suspend fun saveBoard(roomId: Long, board: com.danvics.hearth.core.CallBoard, picture: String, saved: String?) =
        talk.saveBoard(roomId, board, picture, saved)
    // Android passes no APNs environment.
    override suspend fun registerPush(token: String) = talk.registerPush(token, null)

    // The composer's picker, link previews and voice notes' words.
    override suspend fun stickerPicker() = talk.stickerPicker().let { p ->
        StickerPicker(p.packs.map { it.app() }, p.recent.map { it.app() }, p.gifs)
    }
    override suspend fun stickerPicture(sticker: PickerSticker, still: Boolean) = talk.stickerPicture(sticker.core(), still)
    override suspend fun sendSticker(roomId: Long, sticker: PickerSticker) = talk.sendSticker(roomId, sticker.core()).app()
    override fun searchStickers(packs: List<StickerPack>, query: String) =
        talkSearchStickers(packs.map { it.core() }, query, UnicodeNames).map { it.app() }
    override suspend fun gifSearch(stickers: Boolean, query: String) =
        talk.gifSearch(if (stickers) TalkGifKind.STICKERS else TalkGifKind.GIFS, query).map { it.app() }
    override suspend fun gifPicture(url: String) = talk.gifPicture(url)
    override fun sendGif(roomId: Long, gif: GifItem) = talk.sendGif(roomId, gif.core()).app()
    override suspend fun xkcd(query: String) = talk.xkcd(query).map { Comic(it.num, it.title, it.alt) }
    override suspend fun sendXkcd(roomId: Long, comic: Comic) = talk.sendXkcd(roomId, TalkComic(comic.num, comic.title, comic.alt)).app()
    override suspend fun linkPreview(text: String) =
        talk.linkPreview(text)?.let { LinkPreviewDraft(it.url, it.title, it.text, it.site, it.picture) }
    override fun sendText(roomId: Long, text: String, replyTo: String?, preview: LinkPreviewDraft) =
        talk.sendTextWithPreview(roomId, text, replyTo, TalkLinkPreview(preview.url, preview.title, preview.text, preview.site, preview.picture)).app()
    override suspend fun previewPicture(roomId: Long, key: String) = talk.previewPicture(roomId, key)
    override fun voicePlayed(roomId: Long, key: String) = talk.voicePlayed(roomId, key)
    // A mark that could not be written shows the note as not played.
    override fun markVoicePlayed(roomId: Long, key: String) {
        runCatching { talk.markVoicePlayed(roomId, key) }
    }
    override fun transcript(roomId: Long, key: String) = talk.transcript(roomId, key)
    // The cache is the words' only home: a failed write leaves them to be recognised again.
    override fun keepTranscript(roomId: Long, key: String, text: String) {
        runCatching { talk.keepTranscript(roomId, key, text) }
    }
}

/** Unicode's names of an emoji's code points, for the picker's search in words ("heart"). */
private object UnicodeNames : TalkEmojiNames {
    override fun name(emoji: String): String =
        emoji.codePoints().toArray().joinToString(" ") { Character.getName(it) ?: "" }
}

private fun TalkSticker.app() = PickerSticker(id, set, emoji, width.toInt(), height.toInt(), animated, sealed, mime)
private fun PickerSticker.core() = TalkSticker(stickerId, set, emoji, width.toUInt(), height.toUInt(), animated, sealed, mime)
private fun TalkStickerPack.app() = StickerPack(
    id, title, stickers.map { it.app() }, fetching = state is TalkPackState.Fetching, failed = (state as? TalkPackState.Failed)?.reason,
)
private fun StickerPack.core() = TalkStickerPack(
    id, title,
    when { failed != null -> TalkPackState.Failed(failed); fetching -> TalkPackState.Fetching; else -> TalkPackState.Ready },
    stickers.size.toLong(), stickers.map { it.core() },
)
private fun TalkGif.app() = GifItem(kind, id, title, webp, width.toInt(), height.toInt(), page, preview)
private fun GifItem.core() = TalkGif(kind, id, title, webp, width.toUInt(), height.toUInt(), page, preview)

// --- The core's records in the app's types ----------------------------------

private fun TalkKeyState.app() = when (this) {
    TalkKeyState.READY -> KeyState.Ready
    TalkKeyState.NEEDS_PASSKEY -> KeyState.NeedsPasskey
    TalkKeyState.UNAVAILABLE -> KeyState.Unavailable
}

private fun TalkPerson.app() = Person(userId, name, username)

// The core lists only running calls on a room.
private fun TalkCall.app() = Call(id, video, startedBy, joined, active = true)

private fun TalkStatus.app(): Status = when (this) {
    TalkStatus.Sending -> Status.Sending
    TalkStatus.Sent -> Status.Sent
    TalkStatus.Read -> Status.Read
    is TalkStatus.Failed -> Status.Failed(reason)
}

private fun TalkKind.app() = when (this) {
    TalkKind.TEXT -> Kind.Text
    TalkKind.PHOTO -> Kind.Photo
    TalkKind.VIDEO -> Kind.Video
    TalkKind.FILE -> Kind.File
    TalkKind.VOICE -> Kind.Voice
    TalkKind.STICKER -> Kind.Sticker
    TalkKind.GIF -> Kind.Gif
    TalkKind.XKCD -> Kind.Xkcd
    TalkKind.CARD -> Kind.Card
    TalkKind.CALL -> Kind.Call
    TalkKind.NOTICE -> Kind.Notice
    TalkKind.POLL -> Kind.Poll
    TalkKind.DELETED -> Kind.Deleted
    TalkKind.WAITING -> Kind.Waiting
    TalkKind.UNREADABLE -> Kind.Unreadable
}

private fun TalkPreview.app() = Preview(senderName, own, kind.app(), text, durationMs, status.app())

private fun TalkRoom.app() = Room(
    id, when (kind) { TalkRoomKind.DIRECT -> RoomKind.Direct; TalkRoomKind.GROUP -> RoomKind.Group; TalkRoomKind.OWN -> RoomKind.Own },
    name, picture, peer?.app(), last?.app(), lastAtMs, unread.toInt(), pinned, muted, typing, online, call?.app(), members.toInt(),
    standard, copilot, scheduled.toInt(), owner, twin,
)

private fun TalkLater.app() = Later(id, atMs, stale, text, thread)

private fun TalkMedia.app() = Media(mime, name, size, width.toInt(), height.toInt())

private fun TalkBody.app(): Body = when (this) {
    is TalkBody.Text -> Body.Text(text)
    is TalkBody.Photo -> Body.Photo(media.app(), caption)
    is TalkBody.Video -> Body.Video(media.app(), caption)
    is TalkBody.File -> Body.File(media.app(), caption)
    is TalkBody.Voice -> Body.Voice(media.app(), durationMs, waveform.map { it.toInt() and 0xff })
    is TalkBody.Sticker -> Body.Sticker(media.app())
    is TalkBody.Gif -> Body.Gif(url, width.toInt(), height.toInt(), title)
    is TalkBody.Xkcd -> Body.Xkcd(media.app(), num.toInt(), title, alt)
    is TalkBody.Card -> Body.Card(kind, title, sub, url)
    is TalkBody.Call -> Body.Call(hasVideo)
    is TalkBody.Notice -> Body.Notice(line)
    is TalkBody.Poll -> Body.Poll(question, options.map { PollOption(it.text, it.emoji, it.votes.toInt(), it.mine) })
    TalkBody.Deleted -> Body.Deleted
    TalkBody.Waiting -> Body.Waiting
    TalkBody.Unreadable -> Body.Unreadable
}

private fun TalkMessage.app() = Message(
    key, seq, roomId, senderId, senderName, own, bot, sentAtMs, body.app(),
    replyTo?.let { Quote(it.seq, it.senderName, it.text) },
    reactions.map { Reaction(it.emoji, it.count.toInt(), it.mine) },
    status.app(), edited, canDeleteForEveryone, guest, refused,
    replies.toInt(), threadUnread.toInt(), pinned,
    preview?.let { LinkCard(it.url, it.title, it.text, it.site, it.hasPicture) }, forwardedFrom,
)

private fun com.danvics.hearth.core.CallJoin.app() = CallJoin(callId, roomId, url, token, key, keyIndex.toInt(), video)
