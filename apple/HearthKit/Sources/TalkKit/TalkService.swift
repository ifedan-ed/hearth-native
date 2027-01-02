// What Hearth Talk's screens ask of Talk: the core's Talk object
// (docs/plans/talk-core.md, section 7) seen through the app's own types.
// CoreTalk implements it over the core; FakeTalk over the sample chats
// (test builds and the models' tests).

import Foundation
import HearthCore

/// Talk for the signed-in account. Reads are synchronous, from the
/// device's store (the screens draw from them in their first frame);
/// anything that needs Hearth is async. Implementations are safe to call
/// from any thread.
public protocol TalkService: AnyObject, Sendable {
    // MARK: Keys

    func keyState() -> KeyState
    /// Unlocks from what the device keeps, else Hearth's sealed copy, else
    /// sets up; then syncs.
    func open() async throws -> KeyState
    /// The WebAuthn request (JSON, with the PRF input) for the platform's
    /// passkey prompt, when ``KeyState/needsPasskey``.
    func passkeyRequest() throws -> String
    /// The passkey's answer: its id (base64url) and the PRF's output.
    func unlockWithPasskey(credentialId: String, prfOutput: [UInt8]) async throws -> KeyState

    // MARK: The live stream (in the foreground only)

    func start()
    func stop()

    // MARK: Chats

    /// Pinned first, then the newest.
    func rooms() throws -> [Chat]
    func room(id: Int64) throws -> Chat?
    func searchRooms(query: String) throws -> [Chat]
    func unreadTotal() -> UInt32
    func syncRooms() async throws
    /// The chat's picture as a file, or nil when it has none.
    func picture(roomId: Int64) async -> URL?

    // MARK: Messages

    /// Newest last; messages still being sent after the newest.
    func messages(roomId: Int64, beforeSeq: Int64?, limit: UInt32) throws -> [ChatMessage]
    func syncRoom(roomId: Int64) async throws
    /// Fetches an older page; false when there is none.
    func loadOlder(roomId: Int64) async throws -> Bool
    /// Returns the message as it will be shown, at once (optimistic); the
    /// observer tells of its status after.
    func sendText(roomId: Int64, text: String, replyTo: String?) throws -> ChatMessage
    /// Photos, videos and files; the app measures a picture's size.
    func sendFile(roomId: Int64, path: String, mime: String, name: String, width: UInt32, height: UInt32,
                  caption: String, replyTo: String?) throws -> ChatMessage
    func sendVoice(roomId: Int64, path: String, mime: String, durationMs: Int64, waveform: [UInt8]) throws -> ChatMessage
    func edit(roomId: Int64, key: String, text: String) throws
    /// Adds one's reaction, or takes it back when it is there.
    func react(roomId: Int64, key: String, emoji: String) throws
    func delete(roomId: Int64, key: String, forEveryone: Bool) throws
    func retry(roomId: Int64, key: String) throws
    func discard(roomId: Int64, key: String) throws
    func forward(roomId: Int64, key: String, to: [Int64]) async throws
    /// Marks the chat read up to its newest message (Hearth is told).
    func markRead(roomId: Int64) async throws
    /// Acknowledges through the bubble the foreground chat actually showed.
    func readVisible(roomId: Int64, seq: Int64) async throws
    /// One is typing (Hearth is told; the core throttles).
    func typing(roomId: Int64)
    func setPinned(roomId: Int64, on: Bool) async throws
    /// Mutes the chat for the person; Hearth keeps it (every device).
    func setMuted(roomId: Int64, on: Bool) async throws
    /// An attachment's bytes as a file on the device.
    func attachment(roomId: Int64, key: String) async throws -> URL
    /// Leaves a group (a direct chat or Note to self cannot be left).
    func leave(roomId: Int64) async throws
    /// Deletes a chat with its history: from all the person's devices, or
    /// (a group's owner) for everyone in it.
    func deleteChat(roomId: Int64, forEveryone: Bool) async throws

    // MARK: The composer's picker (sealed like any message in an Encrypted chat)

    /// The packs and recent stickers, and whether GIFs are on.
    func stickerPicker() async throws -> StickerPicker
    /// A sticker's picture as a file: the picker's still, or the one a
    /// chat shows (animated when the sticker moves).
    func stickerPicture(_ sticker: PickerSticker, still: Bool) async throws -> URL
    func sendSticker(roomId: Int64, _ sticker: PickerSticker) async throws -> ChatMessage
    /// The stickers whose emoji, its name in words or its pack's title
    /// hold the words.
    func searchStickers(_ packs: [StickerPack], query: String) -> [PickerSticker]
    /// GIPHY's GIFs or stickers for the words (trending for none).
    func gifSearch(kind: GifItem.Kind, query: String) async throws -> [GifItem]
    /// A GIF of GIPHY's (a preview, or a message's) as a file.
    func gifPicture(url: String) async throws -> URL
    func sendGif(roomId: Int64, _ gif: GifItem) throws -> ChatMessage
    /// Comics of Hearth's xkcd index, by number or words.
    func xkcd(query: String) async throws -> [Comic]
    func sendXkcd(roomId: Int64, _ comic: Comic) async throws -> ChatMessage

    // MARK: Link previews (made by this device, sent inside the message)

    /// The preview of the first https link of `text`, fetched by this
    /// device; nil when there is none or the page shows nothing.
    func linkPreview(text: String) async throws -> LinkPreviewDraft?
    /// Words sent with their link's preview.
    func sendText(roomId: Int64, text: String, replyTo: String?, preview: LinkPreviewDraft) throws -> ChatMessage
    /// A message's preview picture (from the chat's sealed copy).
    func previewPicture(roomId: Int64, key: String) async throws -> URL

    // MARK: Voice notes played (on this device) and their queue

    func voicePlayed(roomId: Int64, key: String) -> Bool
    func markVoicePlayed(roomId: Int64, key: String)

    // MARK: Voice notes' words (recognised on this device, never sent)

    func transcript(roomId: Int64, key: String) -> String?
    func keepTranscript(roomId: Int64, key: String, text: String)

    // MARK: A chat's details and tools

    /// The signed-in person's user id.
    func me() -> Int64
    func members(roomId: Int64) async throws -> [ChatMember]
    func addMembers(roomId: Int64, userIds: [Int64]) async throws
    func removeMember(roomId: Int64, userId: Int64) async throws
    func setAbout(roomId: Int64, name: String, description: String) async throws
    /// A group's picture from a file (JPEG or PNG), or nil to remove it.
    func setPicture(roomId: Int64, path: String?, mime: String) async throws
    /// A page of the chat's photos, files or voice messages, newest first.
    func media(roomId: Int64, kind: ChatMediaKind, beforeSeq: Int64?) async throws -> [ChatMessage]
    /// The messages held on the device whose words contain `query`.
    func find(roomId: Int64, query: String) throws -> [ChatMessage]
    /// The Copilot's draft of a reply to a message; nothing is sent.
    func draftReply(roomId: Int64, key: String) async throws -> String

    // MARK: Messages to send later (sealed now, sent by Hearth at the time)

    /// The person's time zone from Hearth's Settings ("" for none).
    func timeZone() async throws -> String
    func schedule(roomId: Int64, text: String, atMs: Int64, thread: Int64) async throws -> LaterMessage
    /// The chat's messages to send later, soonest first.
    func scheduled(roomId: Int64) async throws -> [LaterMessage]
    /// New words, a new time, or both.
    func editLater(roomId: Int64, id: Int64, text: String?, atMs: Int64?) async throws
    func sendLaterNow(roomId: Int64, id: Int64) async throws
    func deleteLater(roomId: Int64, id: Int64) async throws

    // MARK: Pins (messages pinned for everyone in the chat)

    /// The chat's pins from the device, the newest pin first.
    func pins(roomId: Int64) throws -> [PinnedMessage]
    func syncPins(roomId: Int64) async throws
    func setMessagePinned(roomId: Int64, key: String, on: Bool) async throws

    // MARK: Threads (a message's replies)

    /// The root first, then its replies, sends still waiting last.
    func thread(roomId: Int64, rootKey: String) throws -> [ChatMessage]
    func syncThread(roomId: Int64, rootKey: String) async throws
    func markThreadRead(roomId: Int64, rootKey: String) async throws
    func sendThreadReply(roomId: Int64, rootKey: String, text: String) throws -> ChatMessage

    // MARK: People

    func people(query: String) async throws -> [Person]
    func savedMessages() async throws -> Int64

    /// The direct chat with `userId` (made when there is none, Standard or
    /// Encrypted as `standard` says; an existing one keeps its kind).
    func openDirect(userId: Int64, standard: Bool) async throws -> Int64
    /// A new group of these people, Standard or Encrypted (fixed once made).
    func createGroup(name: String, userIds: [Int64], standard: Bool) async throws -> Int64

    // MARK: Calls

    func startCall(roomId: Int64, video: Bool) async throws -> CallTicket
    func joinCall(roomId: Int64, callId: Int64) async throws -> CallTicket
    func declineCall(roomId: Int64, callId: Int64) async throws
    /// End for everyone (a host): false when Hearth says this person may
    /// not (403), and the call screen hides the button.
    func endCall(roomId: Int64, callId: Int64) async throws -> Bool
    /// The call's breakout rooms as this person follows them.
    func breakouts(roomId: Int64, callId: Int64) async throws -> CallBreakouts
    /// LiveKit's address and a token into room `room` of the call (0: the
    /// main room); the key stays the call's.
    func breakoutJoin(roomId: Int64, callId: Int64, room: UInt32) async throws -> (url: String, token: String)
    /// Keeps the call's whiteboard in the chat with its `picture` (a PNG
    /// file), over the last one `saved` of this board; where it is now.
    func saveBoard(roomId: Int64, board: CallBoard, picture: String, saved: String?) async throws -> String?
    /// This device is out of a call the person did not hang up (it ended,
    /// or its connection was lost): the core stops turning its key.
    func leftCall(callId: Int64)
    /// The person hung up: Hearth is told at once (a direct chat's call is
    /// then over for both, as a phone call).
    func hangUpCall(callId: Int64) async

    // MARK: Push

    /// The device's VoIP token (hex) for calls that ring a closed app, with
    /// APNs' environment ("production", "development"). After each
    /// sign-in, and whenever the system hands out a new token.
    func registerPush(token: String, apnsEnvironment: String) async throws
    /// The device's alert token (hex) for Talk's notifications of new
    /// messages, with APNs' environment. After each sign-in, and whenever
    /// the system hands out a new token.
    func registerChatPush(token: String, apnsEnvironment: String) async throws
}

/// Something Talk reported, in order, on the main actor.
public enum TalkEvent: Sendable, Equatable {
    /// A new stream opened. The mounted chat can fetch its missed page.
    case streamResumed
    /// The list changed (a new message, a read mark, a pin).
    case roomsChanged
    /// A chat's messages changed (new, status, reactions, deleted).
    case roomChanged(Int64)
    case typing(roomId: Int64, names: [String])
    case callIncoming(IncomingCall)
    case callChanged(roomId: Int64, callId: Int64, active: Bool)
    /// A call stops ringing on this device: over, or answered or
    /// declined on another device of the person.
    case ringStopped(roomId: Int64, callId: Int64)
    /// A call's media key changed (someone left: the key turns).
    case callKey(callId: Int64, key: [UInt8], keyIndex: UInt32)
    case keyState(KeyState)
}

/// Talk's reports as one stream: the service (or the core's observer)
/// yields from any thread; the app model reads it on the main actor.
public final class TalkEvents: Sendable {
    public let stream: AsyncStream<TalkEvent>
    private let continuation: AsyncStream<TalkEvent>.Continuation

    public init() {
        (stream, continuation) = AsyncStream.makeStream(of: TalkEvent.self)
    }

    public func yield(_ event: TalkEvent) {
        continuation.yield(event)
    }
}
