package com.danvics.hearth.talk.model

import kotlinx.coroutines.flow.Flow

/**
 * Everything the screens ask of Talk: the core's Talk interface
 * (docs/plans/talk-core.md, section 7) one to one, in the app's types.
 * Reads are synchronous and come from the device's store (they must stay
 * fast: the list and a chat draw from them in their first frame); anything
 * that goes to Hearth suspends. Sends return the message at once
 * (optimistic: sealed and queued) and their progress arrives as
 * [TalkEvent.RoomChanged].
 *
 * Two implementations: CoreTalk over the core, and SampleTalk, the test
 * builds' sample chats (the design's mockups as data), so the screens and
 * their pictures exist without a Hearth.
 */
interface TalkService {
    /** What the core reports: changes, typing, calls, the key. */
    val events: Flow<TalkEvent>

    // The key.
    fun keyState(): KeyState
    /** Opens the key from what is kept (or Hearth's sealed copy), then syncs. */
    suspend fun open(): KeyState
    fun passkeyRequest(): PasskeyRequest
    suspend fun unlockWithPasskey(credentialId: String, prfOutput: ByteArray): KeyState

    // The live stream, while the app is in front.
    fun start()
    fun stop()

    // Chats.
    /** Pinned first, then newest. */
    fun rooms(): List<Room>
    /** Device time before requesting the last list applied to the store.
     *  Zero when the list is cached or the service has no server. */
    fun listRequestedMs(): Long = 0L
    fun room(id: Long): Room?
    /** Filter a snapshot already read from the store, in its existing order. */
    fun searchRooms(rooms: List<Room>, query: String): List<Room>
    fun unreadTotal(): Int
    suspend fun syncRooms()
    /** A chat's photo as a file on the device; null when it has none. */
    suspend fun picture(roomId: Long): String?

    // Messages.
    /** Newest last; messages still sending after the newest. */
    fun messages(roomId: Long, beforeSeq: Long?, limit: Int): List<Message>
    suspend fun syncRoom(roomId: Long)
    /** Fetches older messages into the store; false when there are no more. */
    suspend fun loadOlder(roomId: Long): Boolean
    fun sendText(roomId: Long, text: String, replyTo: String?): Message
    fun sendFile(roomId: Long, path: String, mime: String, name: String, width: Int, height: Int, caption: String, replyTo: String?): Message
    /** [mime] is audio/mp4 (AAC), as the web's voice notes. */
    fun sendVoice(roomId: Long, path: String, mime: String, durationMs: Long, waveform: List<Int>): Message
    fun edit(roomId: Long, key: String, text: String)
    /** Toggles the person's [emoji] on the message. */
    fun react(roomId: Long, key: String, emoji: String)
    fun delete(roomId: Long, key: String, forEveryone: Boolean)
    fun retry(roomId: Long, key: String)
    fun discard(roomId: Long, key: String)
    suspend fun forward(roomId: Long, key: String, to: List<Long>)
    /** The attachment's bytes as a plain file on the device. */
    suspend fun attachment(roomId: Long, key: String): String

    // The composer's picker (sealed like any message in an Encrypted chat).
    /** The packs and recent stickers, and whether GIFs are on. */
    suspend fun stickerPicker(): StickerPicker
    /** A sticker's picture as a file: the picker's still, or a chat's. */
    suspend fun stickerPicture(sticker: PickerSticker, still: Boolean): String
    suspend fun sendSticker(roomId: Long, sticker: PickerSticker): Message
    /** The stickers whose emoji, its name in words or its pack's title hold the words. */
    fun searchStickers(packs: List<StickerPack>, query: String): List<PickerSticker>
    /** GIPHY's GIFs ([stickers] false) or stickers for the words (trending for none). */
    suspend fun gifSearch(stickers: Boolean, query: String): List<GifItem>
    /** A GIF of GIPHY's (a preview, or a message's) as a file. */
    suspend fun gifPicture(url: String): String
    fun sendGif(roomId: Long, gif: GifItem): Message
    /** Comics of Hearth's xkcd index, by number or words. */
    suspend fun xkcd(query: String): List<Comic>
    suspend fun sendXkcd(roomId: Long, comic: Comic): Message

    // Link previews: made by this device, sent inside the message.
    /** The preview of the first https link of [text]; null for none. */
    suspend fun linkPreview(text: String): LinkPreviewDraft?
    fun sendText(roomId: Long, text: String, replyTo: String?, preview: LinkPreviewDraft): Message
    /** A message's preview picture (from the chat's sealed copy). */
    suspend fun previewPicture(roomId: Long, key: String): String

    // Voice notes played on this device (their marks), for the run of notes.
    fun voicePlayed(roomId: Long, key: String): Boolean
    fun markVoicePlayed(roomId: Long, key: String)

    // Voice notes' words: recognised on this device, kept in its cache, never sent.
    fun transcript(roomId: Long, key: String): String?
    fun keepTranscript(roomId: Long, key: String, text: String)

    // Pins: messages pinned for everyone in the chat.
    /** The chat's pins from the device, the newest pin first. */
    fun pins(roomId: Long): List<Pinned>
    suspend fun syncPins(roomId: Long)
    suspend fun setMessagePinned(roomId: Long, key: String, on: Boolean)

    // A chat's details and tools.
    /** The signed-in person's user id. */
    fun me(): Long
    suspend fun members(roomId: Long): List<Member>
    suspend fun addMembers(roomId: Long, userIds: List<Long>)
    suspend fun removeMember(roomId: Long, userId: Long)
    suspend fun setAbout(roomId: Long, name: String, description: String)
    /** A group's picture from a file on the device; null removes it. */
    suspend fun setPicture(roomId: Long, path: String?, mime: String)
    /** A page of the chat's photos, files or voice messages, newest first. */
    suspend fun media(roomId: Long, kind: MediaKind, beforeSeq: Long?): List<Message>
    /** The messages held on the device whose words contain [query]. */
    fun find(roomId: Long, query: String): List<Message>
    /** The Copilot's draft of a reply to a message; nothing is sent. */
    suspend fun draftReply(roomId: Long, key: String): String

    // Messages to send later: sealed now, sent by Hearth at the time.
    /** The person's time zone from Hearth's Settings ("" for none). */
    suspend fun timeZone(): String
    suspend fun schedule(roomId: Long, text: String, atMs: Long, thread: Long = 0): Later
    suspend fun scheduled(roomId: Long): List<Later>
    /** New words, a new time, or both. */
    suspend fun editLater(roomId: Long, id: Long, text: String?, atMs: Long?)
    suspend fun sendLaterNow(roomId: Long, id: Long)
    suspend fun deleteLater(roomId: Long, id: Long)

    // Threads: a message's replies.
    /** The root first, then its replies, sends still waiting last. */
    fun thread(roomId: Long, rootKey: String): List<Message>
    suspend fun syncThread(roomId: Long, rootKey: String)
    suspend fun markThreadRead(roomId: Long, rootKey: String)
    fun sendThreadReply(roomId: Long, rootKey: String, text: String): Message

    // Marks.
    /** Marks the chat read up to its newest message. */
    fun markRead(roomId: Long)
    /** Acknowledges only through the numbered bubble on screen. */
    suspend fun readVisible(roomId: Long, seq: Long)
    fun typing(roomId: Long)
    suspend fun setPinned(roomId: Long, on: Boolean)
    /** Mutes the chat for the person; Hearth keeps it (every device). */
    suspend fun setMuted(roomId: Long, on: Boolean)
    /** Leaves a group (a direct chat or Note to self cannot be left). */
    suspend fun leave(roomId: Long)
    /** Deletes a chat with its history: from all the person's devices, or
     *  (a group's owner) for everyone in it. */
    suspend fun deleteChat(roomId: Long, forEveryone: Boolean)

    // People.
    suspend fun people(query: String): List<Person>
    suspend fun savedMessages(): Long

    /** The direct chat with [userId], made when there is none as Standard
     *  or Encrypted ([standard]); one that exists keeps its kind. */
    suspend fun openDirect(userId: Long, standard: Boolean): Long
    /** A new group, Standard or Encrypted (fixed once made). */
    suspend fun createGroup(name: String, userIds: List<Long>, standard: Boolean): Long

    // Calls.
    suspend fun startCall(roomId: Long, video: Boolean): CallJoin
    suspend fun joinCall(roomId: Long, callId: Long): CallJoin
    suspend fun declineCall(roomId: Long, callId: Long)
    /** This device is out of a call the person did not hang up (it ended,
     *  or its connection was lost). */
    fun leftCall(callId: Long)
    /** The person hung up: Hearth is told at once (a direct chat's call is
     *  then over for both, as a phone call); returns once Hearth answered
     *  or after two seconds, before the call leaves LiveKit. */
    suspend fun hangUpCall(callId: Long)
    /** End for everyone (a host): false when Hearth says this person may
     *  not (403), and the call screen hides the button. */
    suspend fun endCall(roomId: Long, callId: Long): Boolean
    /** The call's breakout rooms as this person follows them. */
    suspend fun breakouts(roomId: Long, callId: Long): CallBreakouts
    /** LiveKit's address and a token into room [room] of the call (0: the
     *  main room); the key stays the call's. */
    suspend fun breakoutJoin(roomId: Long, callId: Long, room: Int): Pair<String, String>
    /** Keeps the call's whiteboard in the chat with its [picture] (a PNG
     *  file), over the last one [saved] of this board; where it is now. */
    suspend fun saveBoard(roomId: Long, board: com.danvics.hearth.core.CallBoard, picture: String, saved: String?): String?

    // Push.
    /** Gives Hearth this device's push token (FCM), so calls ring a closed app. */
    suspend fun registerPush(token: String)
}
