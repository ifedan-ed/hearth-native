// Hearth Talk's values as the screens use them: chats, messages, people
// and calls. They mirror the core's Talk records (docs/plans/talk-core.md,
// section 7) one to one under the app's own names, so the screens and
// their tests run over the sample service (FakeTalk) and the core's Talk
// alike; CoreTalk maps the core's records onto these.

import Foundation

/// What kind of chat a room is.
public enum ChatKind: Sendable, Equatable {
    /// Two people.
    case direct
    /// Three or more, with a name of their own.
    case group
    /// One's own notes to self.
    case own
}

/// A person on this Hearth.
public struct Person: Sendable, Equatable, Hashable {
    public let userId: Int64
    public let name: String
    public let username: String

    public init(userId: Int64, name: String, username: String) {
        self.userId = userId
        self.name = name
        self.username = username
    }
}

/// What a message holds, without its content (the list's preview, the
/// quote's icon).
public enum MessageKind: Sendable, Equatable {
    case text, photo, video, file, voice, sticker, gif, xkcd, card, call, notice, poll, deleted, waiting, unreadable

    /// Its words where the core has none to give.
    var words: String? {
        switch self {
        case .deleted: "Deleted"
        case .waiting: "Waiting for this message"
        case .unreadable: "Cannot be read on this device"
        default: nil
        }
    }
}

/// One answer of a poll: its words, the reaction that votes for it (1️⃣,
/// 2️⃣, ...; empty past the tenth, which cannot be voted for) and its votes.
public struct PollOption: Sendable, Equatable {
    public let text: String
    public let emoji: String
    public let votes: UInt32
    /// The person voted for it.
    public let mine: Bool

    public init(text: String, emoji: String, votes: UInt32 = 0, mine: Bool = false) {
        self.text = text
        self.emoji = emoji
        self.votes = votes
        self.mine = mine
    }
}

/// Where one's own message stands. Hearth has no "delivered": the second
/// tick means read.
public enum MessageStatus: Sendable, Equatable {
    /// In the outbox (sealed, not yet accepted by Hearth).
    case sending
    case sent
    case read
    /// Could not be sent; `reason` in Hearth's or the core's words.
    case failed(reason: String)
}

/// A chat's last message, one line in the list.
public struct Preview: Sendable, Equatable {
    /// The sender's name, in groups only.
    public let senderName: String?
    public let own: Bool
    public let kind: MessageKind
    /// The text, a caption or a file's name.
    public let text: String
    /// A voice note's length.
    public let durationMs: Int64
    public let status: MessageStatus

    public init(senderName: String? = nil, own: Bool = false, kind: MessageKind, text: String, durationMs: Int64 = 0,
                status: MessageStatus = .sent) {
        self.senderName = senderName
        self.own = own
        self.kind = kind
        self.text = text
        self.durationMs = durationMs
        self.status = status
    }
}

/// A call going on in a room.
public struct CallInfo: Sendable, Equatable {
    public let id: Int64
    public let video: Bool
    public let startedBy: Int64
    public let joined: [Int64]
    public let active: Bool

    public init(id: Int64, video: Bool, startedBy: Int64, joined: [Int64], active: Bool) {
        self.id = id
        self.video = video
        self.startedBy = startedBy
        self.joined = joined
        self.active = active
    }
}

/// A chat, as the list shows it.
public struct Chat: Sendable, Equatable, Identifiable {
    public let id: Int64
    public let kind: ChatKind
    public let name: String
    /// The picture's version, 0 for none (``TalkService/picture(roomId:)``);
    /// without one the chat shows the name's initials (every direct chat in
    /// a real build: Hearth keeps no person's photo).
    public let picture: Int64
    /// The other person of a direct chat.
    public let peer: Person?
    public let last: Preview?
    public let lastAtMs: Int64
    public let unread: UInt32
    /// Hearth's favourite: shown in the row of photos at the top.
    public let pinned: Bool
    /// Kept on the device only: no sound, a grey badge.
    public let muted: Bool
    /// Who is typing now.
    public let typing: [String]
    /// The other person of a direct chat is online.
    public let online: Bool
    public let call: CallInfo?
    public let members: UInt32
    /// A Standard room (Hearth can read it), not an Encrypted one: marked
    /// with an open lock in the list and the header. Fixed once made.
    public let standard: Bool
    /// The Copilot is in the chat: a Standard chat's messages then offer
    /// its draft of a reply.
    public let copilot: Bool
    /// The person's messages to send later in the chat.
    public let scheduled: UInt32
    /// The person owns the group, and may delete it for everyone.
    public let owner: Bool
    /// A direct chat whose person has another direct chat with one, of the
    /// other kind (Hearth keeps one Standard and one Encrypted a pair): the
    /// list then marks the Encrypted one with a closed lock, as the web does.
    public let twin: Bool

    public init(id: Int64, kind: ChatKind, name: String, picture: Int64, peer: Person? = nil, last: Preview?,
                lastAtMs: Int64, unread: UInt32 = 0, pinned: Bool = false, muted: Bool = false, typing: [String] = [],
                online: Bool = false, call: CallInfo? = nil, members: UInt32 = 2, standard: Bool = false, copilot: Bool = false,
                scheduled: UInt32 = 0, owner: Bool = false, twin: Bool = false) {
        self.id = id
        self.kind = kind
        self.name = name
        self.picture = picture
        self.peer = peer
        self.last = last
        self.lastAtMs = lastAtMs
        self.unread = unread
        self.pinned = pinned
        self.muted = muted
        self.typing = typing
        self.online = online
        self.call = call
        self.members = members
        self.standard = standard
        self.copilot = copilot
        self.scheduled = scheduled
        self.owner = owner
        self.twin = twin
    }

    /// The same chat with some fields changed (the sample service's and
    /// the tests' edits).
    public func with(pinned: Bool? = nil, muted: Bool? = nil, unread: UInt32? = nil, typing: [String]? = nil,
                     last: Preview?? = nil, lastAtMs: Int64? = nil, name: String? = nil, picture: Int64? = nil,
                     members: UInt32? = nil, scheduled: UInt32? = nil) -> Chat {
        Chat(id: id, kind: kind, name: name ?? self.name, picture: picture ?? self.picture, peer: peer, last: last ?? self.last,
             lastAtMs: lastAtMs ?? self.lastAtMs, unread: unread ?? self.unread, pinned: pinned ?? self.pinned,
             muted: muted ?? self.muted, typing: typing ?? self.typing, online: online, call: call, members: members ?? self.members,
             standard: standard, copilot: copilot, scheduled: scheduled ?? self.scheduled, owner: owner, twin: twin)
    }
}

/// One of the person's messages to send later: Hearth sends it at `atMs`
/// (sealed by this device when written). `stale`: the chat's keys moved
/// on, and the core seals it again by itself. `thread`: the thread's root
/// seq it replies in, 0 for the chat.
public struct LaterMessage: Sendable, Equatable, Identifiable {
    public let id: Int64
    public let atMs: Int64
    public let stale: Bool
    public let text: String
    public let thread: Int64

    public init(id: Int64, atMs: Int64, stale: Bool = false, text: String, thread: Int64 = 0) {
        self.id = id
        self.atMs = atMs
        self.stale = stale
        self.text = text
        self.thread = thread
    }
}

/// An attachment's description; its bytes come from
/// ``TalkService/attachment(roomId:key:)``.
public struct Media: Sendable, Equatable {
    public let mime: String
    public let name: String
    public let size: Int64
    public let width: UInt32
    public let height: UInt32

    public init(mime: String, name: String, size: Int64, width: UInt32 = 0, height: UInt32 = 0) {
        self.mime = mime
        self.name = name
        self.size = size
        self.width = width
        self.height = height
    }
}

/// A message's content.
public enum MessageBody: Sendable, Equatable {
    case text(String)
    case photo(Media, caption: String)
    case video(Media, caption: String)
    case file(Media, caption: String)
    /// `waveform`: 48 bars, 0 to 255.
    case voice(Media, durationMs: Int64, waveform: [UInt8])
    case sticker(Media)
    case gif(url: String, width: UInt32, height: UInt32, title: String)
    case xkcd(Media, num: Int64, title: String, alt: String)
    case card(kind: String, title: String, sub: String, url: String)
    case call(video: Bool)
    /// Something that happened in the room (someone joined), centred.
    case notice(String)
    /// A poll (a Standard room's /poll); a vote is the option's emoji given
    /// as a reaction.
    case poll(question: String, options: [PollOption])
    case deleted
    /// Its key has not come to this device yet: it opens by itself then.
    case waiting
    case unreadable

    /// The kind, for quotes and previews.
    public var kind: MessageKind {
        switch self {
        case .text: .text
        case .photo: .photo
        case .video: .video
        case .file: .file
        case .voice: .voice
        case .sticker: .sticker
        case .gif: .gif
        case .xkcd: .xkcd
        case .card: .card
        case .call: .call
        case .notice: .notice
        case .poll: .poll
        case .deleted: .deleted
        case .waiting: .waiting
        case .unreadable: .unreadable
        }
    }

    /// A file to open, not a picture in the chat: a file, a video, or a
    /// picture this device could not draw (`undrawn`).
    public func opensAsFile(undrawn: Bool) -> Bool {
        switch self {
        case .file, .video: true
        case .photo: undrawn
        default: false
        }
    }

    /// The name such a file is shown by, over the words sent with it.
    public var fileName: String {
        switch self {
        case .file(let m, _): m.name
        case .photo(let m, _): m.name.isEmpty ? "Photo" : m.name
        case .video: "Video"
        default: ""
        }
    }

    /// The words a copy takes, or nil for content with none.
    public var copyText: String? {
        switch self {
        case .text(let t): t
        case .photo(_, let c), .video(_, let c), .file(_, let c): c.isEmpty ? nil : c
        case .card(_, let title, _, let url): "\(title) \(url)"
        case .gif(let url, _, _, _): url
        case .poll(let question, let options): ([question] + options.map(\.text)).joined(separator: "\n")
        default: nil
        }
    }

    /// Something people answer in a thread (not a call's line, a notice or
    /// a deleted message).
    public var threadable: Bool {
        switch self {
        case .call, .notice, .deleted, .waiting, .unreadable: false
        default: true
        }
    }

    /// Shown on its own, with no bubble (stickers, GIFs, comics).
    public var standsAlone: Bool {
        switch self {
        case .sticker, .gif, .xkcd: true
        default: false
        }
    }
}

/// The message a reply quotes.
public struct Quote: Sendable, Equatable {
    public let seq: Int64
    public let senderName: String
    public let text: String

    public init(seq: Int64, senderName: String, text: String) {
        self.seq = seq
        self.senderName = senderName
        self.text = text
    }
}

/// One emoji's reactions on a message.
public struct Reaction: Sendable, Equatable {
    public let emoji: String
    public let count: UInt32
    /// One of them is one's own (a tap takes it back).
    public let mine: Bool

    public init(emoji: String, count: UInt32, mine: Bool) {
        self.emoji = emoji
        self.count = count
        self.mine = mine
    }
}

/// A message in a chat.
public struct ChatMessage: Sendable, Equatable, Identifiable {
    /// Stable from the optimistic send on: the list's identity and the
    /// handle of every call about this message.
    public let key: String
    /// Hearth's number for it (0 while it is being sent).
    public let seq: Int64
    public let roomId: Int64
    public let senderId: Int64
    public let senderName: String
    public let own: Bool
    /// Written by a bot (the Copilot, or in a Standard room a webhook, a
    /// bot or a command): ``senderName`` is the bot's, shown with a bot mark.
    public let bot: Bool
    /// Written by a guest by link (``senderName`` is theirs).
    public let guest: Bool
    /// A bot's refusal: the Copilot could not answer.
    public let refused: Bool
    public let sentAtMs: Int64
    public let body: MessageBody
    public let replyTo: Quote?
    public let reactions: [Reaction]
    public let status: MessageStatus
    public let edited: Bool
    public let canDeleteForEveryone: Bool
    /// A thread's root: its replies (0: none) and those not read.
    public let replies: UInt32
    public let threadUnread: UInt32
    /// Pinned in the chat, for everyone in it.
    public let pinned: Bool
    /// The card of its link, as the sender's device made it.
    public let preview: LinkCard?
    /// Forwarded from whoever wrote it first.
    public let forwardedFrom: String?

    public var id: String { key }

    public init(key: String, seq: Int64, roomId: Int64, senderId: Int64, senderName: String, own: Bool, bot: Bool = false,
                guest: Bool = false, refused: Bool = false, sentAtMs: Int64, body: MessageBody, replyTo: Quote? = nil, reactions: [Reaction] = [],
                status: MessageStatus = .sent, edited: Bool = false, canDeleteForEveryone: Bool = false,
                replies: UInt32 = 0, threadUnread: UInt32 = 0, pinned: Bool = false, preview: LinkCard? = nil,
                forwardedFrom: String? = nil) {
        self.key = key
        self.seq = seq
        self.roomId = roomId
        self.senderId = senderId
        self.senderName = senderName
        self.own = own
        self.bot = bot
        self.guest = guest
        self.refused = refused
        self.sentAtMs = sentAtMs
        self.body = body
        self.replyTo = replyTo
        self.reactions = reactions
        self.status = status
        self.edited = edited
        self.canDeleteForEveryone = canDeleteForEveryone
        self.replies = replies
        self.threadUnread = threadUnread
        self.pinned = pinned
        self.preview = preview
        self.forwardedFrom = forwardedFrom
    }

    /// The same message with other reactions, status or body (the sample
    /// service's edits).
    public func with(reactions: [Reaction]? = nil, status: MessageStatus? = nil, body: MessageBody? = nil,
                     seq: Int64? = nil, edited: Bool? = nil, replies: UInt32? = nil, pinned: Bool? = nil) -> ChatMessage {
        ChatMessage(key: key, seq: seq ?? self.seq, roomId: roomId, senderId: senderId, senderName: senderName, own: own,
                    bot: bot, guest: guest, refused: refused, sentAtMs: sentAtMs, body: body ?? self.body, replyTo: replyTo,
                    reactions: reactions ?? self.reactions, status: status ?? self.status, edited: edited ?? self.edited,
                    canDeleteForEveryone: canDeleteForEveryone, replies: replies ?? self.replies, threadUnread: threadUnread,
                    pinned: pinned ?? self.pinned, preview: preview, forwardedFrom: forwardedFrom)
    }

    /// One line of what the message says, for a quote, the pinned bar or
    /// a preview: a person's words without their Markdown marks.
    public var summary: String {
        switch body {
        case .text(let t): MessageText.plain(t)
        case .photo(_, let c): c.isEmpty ? "Photo" : MessageText.plain(c)
        case .video(_, let c): c.isEmpty ? "Video" : MessageText.plain(c)
        case .file(let m, _): m.name
        case .voice(_, let d, _): Durations.clock(ms: d)
        case .sticker: "Sticker"
        case .gif(_, _, _, let title): title.isEmpty ? "GIF" : title
        case .xkcd(_, _, let title, _): title
        case .card(_, let title, _, _): title
        case .call(let video): video ? "Video call" : "Call"
        case .notice(let t): t
        case .poll(let question, _): question
        case .deleted, .waiting, .unreadable: body.kind.words ?? ""
        }
    }
}

/// Whether this device can read Talk's messages.
public enum KeyState: Sendable, Equatable {
    case ready
    /// Hearth's sealed copy is off and this device holds no key: the
    /// person unlocks with a passkey.
    case needsPasskey
    /// Offline with no key yet.
    case unavailable
}

/// A call's breakout rooms as this device follows them (Hearth's
/// breakouts.go): open or not, the room this person belongs in (0: the
/// main room), and when the host's timer brings everyone back; `host`:
/// this person hosts the call (its starter or a group's owner) and may end
/// it for everyone.
public struct CallBreakouts: Sendable, Equatable {
    public let open: Bool
    public let room: UInt32
    public let endsAt: Date?
    public let host: Bool

    public init(open: Bool, room: UInt32, endsAt: Date?, host: Bool = false) {
        self.open = open
        self.room = room
        self.endsAt = endsAt
        self.host = host
    }

    /// Never split.
    public static let none = CallBreakouts(open: false, room: 0, endsAt: nil)
}

/// What joining a call needs: LiveKit's room and the media key.
public struct CallTicket: Sendable, Equatable {
    public let callId: Int64
    public let roomId: Int64
    /// LiveKit's address.
    public let url: String
    public let token: String
    /// The raw 32 bytes of the shared media key (LiveKit's frame
    /// encryption, ratchet salt "LKFrameEncryptionKey").
    public let key: [UInt8]
    public let keyIndex: UInt32
    public let video: Bool

    public init(callId: Int64, roomId: Int64, url: String, token: String, key: [UInt8], keyIndex: UInt32, video: Bool) {
        self.callId = callId
        self.roomId = roomId
        self.url = url
        self.token = token
        self.key = key
        self.keyIndex = keyIndex
        self.video = video
    }
}

/// A call push (VoIP), read by the core from Hearth's payload: no key is
/// ever in a push.
public struct PushedCall: Sendable, Equatable {
    public enum State: Sendable, Equatable {
        /// A call started: ring (CallKit, at once).
        case ring
        /// Answered on another of the person's devices: stop ringing.
        case answered
        /// Declined or over: stop ringing.
        case end
    }

    public let roomId: Int64
    public let callId: Int64
    public let callerName: String
    public let video: Bool
    public let state: State

    public init(roomId: Int64, callId: Int64, callerName: String, video: Bool, state: State) {
        self.roomId = roomId
        self.callId = callId
        self.callerName = callerName
        self.video = video
        self.state = state
    }
}

/// Someone is calling.
public struct IncomingCall: Sendable, Equatable {
    public let callId: Int64
    public let roomId: Int64
    public let callerId: Int64
    public let callerName: String
    public let video: Bool

    public init(callId: Int64, roomId: Int64, callerId: Int64, callerName: String, video: Bool) {
        self.callId = callId
        self.roomId = roomId
        self.callerId = callerId
        self.callerName = callerName
        self.video = video
    }
}

/// A message pinned in a chat, as its pinned bar shows it.
public struct PinnedMessage: Sendable, Equatable, Identifiable {
    public let message: ChatMessage
    /// Who pinned it.
    public let pinnedBy: String
    public let pinnedAtMs: Int64

    public var id: String { message.key }

    public init(message: ChatMessage, pinnedBy: String, pinnedAtMs: Int64) {
        self.message = message
        self.pinnedBy = pinnedBy
        self.pinnedAtMs = pinnedAtMs
    }
}

/// A member of a chat, as its details list them.
public struct ChatMember: Sendable, Equatable, Identifiable {
    public let userId: Int64
    public let name: String
    public let username: String
    /// The chat's owner (may take people out).
    public let owner: Bool
    /// Waiting for the chat's keys from a member's device.
    public let pending: Bool

    public var id: Int64 { userId }

    public init(userId: Int64, name: String, username: String, owner: Bool, pending: Bool = false) {
        self.userId = userId
        self.name = name
        self.username = username
        self.owner = owner
        self.pending = pending
    }
}

/// Which of a chat's media its details list.
public enum ChatMediaKind: Sendable, Equatable, CaseIterable {
    case media, file, voice
}

/// A message's link card: what the sender's device read of the page.
public struct LinkCard: Sendable, Equatable {
    public let url: String
    public let title: String
    public let text: String
    public let site: String
    /// It has a picture (``TalkService/previewPicture(roomId:key:)``).
    public let hasPicture: Bool

    public init(url: String, title: String, text: String, site: String, hasPicture: Bool) {
        self.url = url
        self.title = title
        self.text = text
        self.site = site
        self.hasPicture = hasPicture
    }
}

/// A link's preview made on this device while the message is written.
public struct LinkPreviewDraft: Sendable, Equatable {
    public let url: String
    public let title: String
    public let text: String
    public let site: String
    /// Its picture in the cache, if the page had one that could be taken.
    public let picture: String?

    public init(url: String, title: String, text: String, site: String, picture: String?) {
        self.url = url
        self.title = title
        self.text = text
        self.site = site
        self.picture = picture
    }
}
