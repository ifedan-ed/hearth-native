package com.danvics.hearth.talk.model

/*
 * Talk's data as the screens see it: the shapes of the core's Talk interface
 * (docs/plans/talk-core.md, section 7), held in the app's own types so the
 * screens, their models and the sample chats of the test builds work the
 * same over the core (CoreTalk) or the stand-in data (SampleTalk). Times
 * are Unix milliseconds; ids are Hearth's.
 */

/** Whether this device can read Talk: the person's key is open, or what
 *  is missing. */
enum class KeyState {
    /** The key is open: chats can be read and sent. */
    Ready,
    /** Hearth keeps no sealed copy and this device has no key: the
     *  person's passkey opens it (PRF). */
    NeedsPasskey,
    /** Offline with no key on the device yet. */
    Unavailable,
}

/** A chat's kind. [Own] is the person's own notes-to-self chat. */
enum class RoomKind { Direct, Group, Own }

/** A message's kind, for the list's one-line preview. */
enum class Kind { Text, Photo, Video, File, Voice, Sticker, Gif, Xkcd, Card, Call, Notice, Poll, Deleted, Waiting, Unreadable }

/** Where a message stands. There is no "delivered": the second tick means
 *  read (Hearth keeps read marks only). */
sealed interface Status {
    data object Sending : Status
    data object Sent : Status
    data object Read : Status
    data class Failed(val reason: String) : Status
}

/** Someone on Hearth. */
data class Person(val userId: Long, val name: String, val username: String)

/** A call under way in a chat. */
data class Call(val id: Long, val video: Boolean, val startedBy: Long, val joined: List<Long>, val active: Boolean)

/** The last message of a chat, as its row shows it. [senderName] only in
 *  groups; [text] is the text, the caption or the file's name. */
data class Preview(
    val senderName: String?,
    val own: Boolean,
    val kind: Kind,
    val text: String,
    val durationMs: Long,
    val status: Status,
)

/** One chat of the list. [pinned] is Hearth's favourite; [muted] is kept
 *  on the device only. [picture] is the chat's photo's version (0: none;
 *  TalkService.picture fetches it): a group's own picture. Hearth has no
 *  photos of people, so a direct chat shows initials. [standard]: a
 *  Standard room (Hearth can read it), marked with an open lock in the list
 *  and the header; otherwise Encrypted. Fixed once made. */
data class Room(
    val id: Long,
    val kind: RoomKind,
    val name: String,
    val picture: Long,
    val peer: Person?,
    val last: Preview?,
    val lastAtMs: Long,
    val unread: Int,
    val pinned: Boolean,
    val muted: Boolean,
    val typing: List<String>,
    val online: Boolean,
    val call: Call?,
    val members: Int,
    val standard: Boolean = false,
    /** The Copilot is in the chat (a Standard chat's messages then offer
     *  its draft of a reply). */
    val copilot: Boolean = false,
    /** The person's messages to send later in the chat. */
    val scheduled: Int = 0,
    /** The person owns the group, and may delete it for everyone. */
    val owner: Boolean = false,
    /** A direct chat whose person has another direct chat with one, of the
     *  other kind (Hearth keeps one Standard and one Encrypted a pair): the
     *  list then marks the Encrypted one with a closed lock, as the web does. */
    val twin: Boolean = false,
)

/** One of the person's messages to send later: Hearth sends it at [atMs]
 *  (sealed by this device when written). [stale]: the chat's keys moved
 *  on, and the core seals it again by itself. [thread]: the thread's root
 *  seq it replies in, 0 for the chat. */
data class Later(val id: Long, val atMs: Long, val stale: Boolean, val text: String, val thread: Long = 0)

/** An attachment's description; the bytes come from TalkService.attachment. */
data class Media(val mime: String, val name: String, val size: Long, val width: Int, val height: Int)

/** What a message holds. */
sealed interface Body {
    data class Text(val text: String) : Body
    data class Photo(val media: Media, val caption: String) : Body
    data class Video(val media: Media, val caption: String) : Body
    data class File(val media: Media, val caption: String) : Body
    /** [waveform]: 48 bars, 0 to 255. */
    data class Voice(val media: Media, val durationMs: Long, val waveform: List<Int>) : Body
    data class Sticker(val media: Media) : Body
    data class Gif(val url: String, val width: Int, val height: Int, val title: String) : Body
    data class Xkcd(val media: Media, val num: Int, val title: String, val alt: String) : Body
    data class Card(val kind: String, val title: String, val sub: String, val url: String) : Body
    /** A call happened in the chat (its line in the history). */
    data class Call(val video: Boolean) : Body
    data class Notice(val text: String) : Body
    /** A poll (a Standard room's /poll); a vote is the option's emoji given
     *  as a reaction. */
    data class Poll(val question: String, val options: List<PollOption>) : Body
    data object Deleted : Body
    /** Its key has not come yet: it opens by itself once it has. */
    data object Waiting : Body
    data object Unreadable : Body
}

/** One answer of a poll: the reaction that votes for it ([emoji]: 1️⃣,
 *  2️⃣, ...; empty past the tenth, which cannot be voted for) and its votes. */
data class PollOption(val text: String, val emoji: String, val votes: Int, val mine: Boolean)

/** The message a reply quotes. */
data class Quote(val seq: Long, val senderName: String, val text: String)

/** One emoji's reactions on a message; [mine] when the person's is among them. */
data class Reaction(val emoji: String, val count: Int, val mine: Boolean)

/**
 * One message. [key] is stable from the moment it is sent on this device
 * (the client id): the list's identity and the handle of every
 * per-message call. [seq] is 0 until Hearth numbers it. [bot]: written by
 * a bot (the Copilot, or in a Standard room a webhook, a bot or a command),
 * [senderName] being the bot's; [guest]: written by a guest by link;
 * [refused]: a bot's refusal (the Copilot could not answer).
 */
data class Message(
    val key: String,
    val seq: Long,
    val roomId: Long,
    val senderId: Long,
    val senderName: String,
    val own: Boolean,
    val bot: Boolean,
    val sentAtMs: Long,
    val body: Body,
    val replyTo: Quote?,
    val reactions: List<Reaction>,
    val status: Status,
    val edited: Boolean,
    val canDeleteForEveryone: Boolean,
    val guest: Boolean = false,
    val refused: Boolean = false,
    /** A thread's root: its replies (0: none) and those not read. */
    val replies: Int = 0,
    val threadUnread: Int = 0,
    /** Pinned in the chat, for everyone in it. */
    val pinned: Boolean = false,
    /** The card of its link, as the sender's device made it. */
    val preview: LinkCard? = null,
    /** Forwarded from whoever wrote it first. */
    val forwardedFrom: String? = null,
)

/** A member of a chat, as its details list them. */
data class Member(val userId: Long, val name: String, val username: String, val owner: Boolean, val pending: Boolean, val guest: Boolean)

/** Which of a chat's media its details list. */
enum class MediaKind { Media, File, Voice }

/** A message pinned in a chat, as its pinned bar shows it. */
data class Pinned(val message: Message, val pinnedBy: String, val pinnedAtMs: Long)

/** What joining a call needs: LiveKit's address and token, and the call's
 *  end-to-end key (the raw 32 bytes, given to LiveKit as the shared key). */
class CallJoin(
    val callId: Long,
    val roomId: Long,
    val url: String,
    val token: String,
    val key: ByteArray,
    val keyIndex: Int,
    val video: Boolean,
)

/**
 * A call's breakout rooms as this device follows them (Hearth's
 * breakouts.go; the web splits a call, the apps follow): open or not, the
 * room this person belongs in (0: the main room), and when the host's
 * timer brings everyone back (Unix ms).
 */
/** A call's breakout plan as this device follows it; [host]: this person
 *  hosts the call (its starter or a group's owner) and may end it for
 *  everyone. */
data class CallBreakouts(val open: Boolean, val room: Int, val endsAtMs: Long?, val host: Boolean = false) {
    companion object {
        /** Never split. */
        val None = CallBreakouts(false, 0, null)
    }
}

/** Someone is calling. */
data class CallInvite(val callId: Long, val roomId: Long, val callerId: Long, val callerName: String, val video: Boolean)

/** A WebAuthn request for the person's passkey with Talk's PRF input
 *  (the JSON Credential Manager takes). */
data class PasskeyRequest(val requestJson: String)

/** What the core tells the screens, from any thread. */
sealed interface TalkEvent {
    data object StreamResumed : TalkEvent
    data object RoomsChanged : TalkEvent
    data class RoomChanged(val roomId: Long) : TalkEvent
    data class Typing(val roomId: Long, val names: List<String>) : TalkEvent
    data class CallIncoming(val invite: CallInvite) : TalkEvent
    data class CallChanged(val roomId: Long, val callId: Long, val active: Boolean) : TalkEvent
    /** A call stops ringing on this device (over, answered or declined on another). */
    data class RingStopped(val roomId: Long, val callId: Long) : TalkEvent
    class CallKey(val callId: Long, val key: ByteArray, val keyIndex: Int) : TalkEvent
    data class KeyChanged(val state: KeyState) : TalkEvent
}

/** A message's link card: what the sender's device read of the page. */
data class LinkCard(val url: String, val title: String, val text: String, val site: String, val hasPicture: Boolean)

/** A link's preview made on this device while the message is written;
 *  [picture] is its file in the cache, if the page had one to take. */
data class LinkPreviewDraft(val url: String, val title: String, val text: String, val site: String, val picture: String?)

/**
 * A sticker the picker offers: of a Telegram pack (sent by reference to
 * the server's picture) or an admin's pack ([sealed]: its picture sealed
 * into the chat). [id] is one id across both kinds.
 */
data class PickerSticker(
    val stickerId: Long,
    val set: Long,
    val emoji: String,
    val width: Int = 256,
    val height: Int = 256,
    val animated: Boolean = false,
    val sealed: Boolean = false,
    val mime: String = "image/webp",
) {
    val id: String get() = (if (sealed) "a" else "t") + stickerId
}

/** A pack in the picker; [failed] says why bringing it in failed. */
data class StickerPack(
    val id: Long,
    val title: String,
    val stickers: List<PickerSticker>,
    val fetching: Boolean = false,
    val failed: String? = null,
)

/** The Stickers tab's packs and recent stickers, and whether GIFs are on. */
data class StickerPicker(val packs: List<StickerPack>, val recent: List<PickerSticker>, val gifs: Boolean)

/** A GIPHY result: what a message carries and the picker's [preview]. */
data class GifItem(
    val kind: String,
    val id: String,
    val title: String,
    val webp: String,
    val width: Int,
    val height: Int,
    val page: String,
    val preview: String,
)

/** A comic of Hearth's xkcd index. */
data class Comic(val num: Long, val title: String, val alt: String)
