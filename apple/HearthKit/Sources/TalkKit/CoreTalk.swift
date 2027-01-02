// TalkService over the core's Talk (docs/plans/talk-core.md, section 7):
// the core's records mapped one to one onto TalkKit's values, and the
// core's observer calls passed on as TalkEvents. Reads are the core's
// store (synchronous); everything that reaches Hearth is async.

import Foundation
import HearthCore

public final class CoreTalk: TalkService, @unchecked Sendable {
    public let events: TalkEvents
    private let talk: Talk
    /// The platform's names of an emoji in words, for the picker's search.
    private let emojiNames: Names

    /// Talk for the signed-in account (the core throws SignedOut without
    /// one). Its reports go to `events`. `emojiNames` gives an emoji's
    /// name in words (the app's: Unicode's names from the system).
    public init(core: any HearthProtocol, emojiNames: @escaping @Sendable (String) -> String) throws {
        let events = TalkEvents()
        self.events = events
        self.emojiNames = Names(emojiNames)
        talk = try core.talk(observer: Observer(events))
    }

    // MARK: Keys

    public func keyState() -> KeyState { Self.key(talk.keyState()) }
    public func open() async throws -> KeyState { Self.key(try await talk.open()) }
    public func passkeyRequest() throws -> String { talk.passkeyRequest().requestJson }
    public func unlockWithPasskey(credentialId: String, prfOutput: [UInt8]) async throws -> KeyState {
        Self.key(try await talk.unlockWithPasskey(credentialId: credentialId, prfOutput: Data(prfOutput)))
    }
    public func start() { talk.start() }
    public func stop() { talk.stop() }

    // MARK: Chats

    public func rooms() throws -> [Chat] { try talk.rooms().map(Self.chat) }
    public func room(id: Int64) throws -> Chat? { try talk.room(roomId: id).map(Self.chat) }
    public func searchRooms(query: String) throws -> [Chat] { try talk.searchRooms(query: query).map(Self.chat) }
    public func unreadTotal() -> UInt32 { (try? talk.unreadTotal()) ?? 0 }
    public func syncRooms() async throws { try await talk.syncRooms() }
    public func picture(roomId: Int64) async -> URL? {
        // No picture and a failed fetch both draw the initials.
        guard let path = try? await talk.picture(roomId: roomId) else { return nil }
        return URL(fileURLWithPath: path)
    }

    // MARK: Messages

    public func messages(roomId: Int64, beforeSeq: Int64?, limit: UInt32) throws -> [ChatMessage] {
        try talk.messages(roomId: roomId, beforeSeq: beforeSeq, limit: limit).map(Self.message)
    }
    public func syncRoom(roomId: Int64) async throws { try await talk.syncRoom(roomId: roomId) }
    public func loadOlder(roomId: Int64) async throws -> Bool { try await talk.loadOlder(roomId: roomId) }
    public func sendText(roomId: Int64, text: String, replyTo: String?) throws -> ChatMessage {
        Self.message(try talk.sendText(roomId: roomId, text: text, replyTo: replyTo))
    }
    public func sendFile(roomId: Int64, path: String, mime: String, name: String, width: UInt32, height: UInt32,
                         caption: String, replyTo: String?) throws -> ChatMessage {
        Self.message(try talk.sendFile(roomId: roomId, path: path, mime: mime, name: name, width: width, height: height,
                                       caption: caption, replyTo: replyTo))
    }
    public func sendVoice(roomId: Int64, path: String, mime: String, durationMs: Int64, waveform: [UInt8]) throws -> ChatMessage {
        Self.message(try talk.sendVoice(roomId: roomId, path: path, mime: mime, durationMs: durationMs, waveform: Data(waveform)))
    }
    public func edit(roomId: Int64, key: String, text: String) throws { try talk.edit(roomId: roomId, key: key, text: text) }
    public func react(roomId: Int64, key: String, emoji: String) throws { try talk.react(roomId: roomId, key: key, emoji: emoji) }
    public func delete(roomId: Int64, key: String, forEveryone: Bool) throws {
        try talk.delete(roomId: roomId, key: key, forEveryone: forEveryone)
    }
    public func retry(roomId: Int64, key: String) throws { try talk.retry(roomId: roomId, key: key) }
    public func discard(roomId: Int64, key: String) throws { try talk.discard(roomId: roomId, key: key) }
    public func forward(roomId: Int64, key: String, to: [Int64]) async throws {
        try await talk.forward(roomId: roomId, key: key, to: to)
    }
    public func markRead(roomId: Int64) async throws { try await talk.markRead(roomId: roomId) }
    public func readVisible(roomId: Int64, seq: Int64) async throws { try await talk.readVisible(roomId: roomId, seq: seq) }
    /// Keystrokes: Hearth is told in the background (the core throttles;
    /// a lost typing mark matters to no one).
    public func typing(roomId: Int64) {
        Task { [talk] in try? await talk.typing(roomId: roomId) }
    }
    public func setPinned(roomId: Int64, on: Bool) async throws { try await talk.setPinned(roomId: roomId, on: on) }
    public func setMuted(roomId: Int64, on: Bool) async throws { try await talk.setMuted(roomId: roomId, on: on) }

    // MARK: The composer's picker

    public func stickerPicker() async throws -> StickerPicker {
        let p = try await talk.stickerPicker()
        return StickerPicker(packs: p.packs.map(Self.pack), recent: p.recent.map(Self.sticker), gifs: p.gifs)
    }
    public func stickerPicture(_ sticker: PickerSticker, still: Bool) async throws -> URL {
        URL(fileURLWithPath: try await talk.stickerPicture(sticker: Self.sticker(sticker), still: still))
    }
    public func sendSticker(roomId: Int64, _ sticker: PickerSticker) async throws -> ChatMessage {
        Self.message(try await talk.sendSticker(roomId: roomId, sticker: Self.sticker(sticker)))
    }
    public func searchStickers(_ packs: [StickerPack], query: String) -> [PickerSticker] {
        talkSearchStickers(packs: packs.map(Self.pack), query: query, names: emojiNames).map(Self.sticker)
    }
    public func gifSearch(kind: GifItem.Kind, query: String) async throws -> [GifItem] {
        try await talk.gifSearch(kind: kind == .gifs ? .gifs : .stickers, query: query).map(Self.gif)
    }
    public func gifPicture(url: String) async throws -> URL {
        URL(fileURLWithPath: try await talk.gifPicture(url: url))
    }
    public func sendGif(roomId: Int64, _ gif: GifItem) throws -> ChatMessage {
        Self.message(try talk.sendGif(roomId: roomId, gif: Self.gif(gif)))
    }
    public func xkcd(query: String) async throws -> [Comic] {
        try await talk.xkcd(query: query).map { Comic(num: $0.num, title: $0.title, alt: $0.alt) }
    }
    public func sendXkcd(roomId: Int64, _ comic: Comic) async throws -> ChatMessage {
        Self.message(try await talk.sendXkcd(roomId: roomId, comic: TalkComic(num: comic.num, title: comic.title, alt: comic.alt)))
    }
    public func linkPreview(text: String) async throws -> LinkPreviewDraft? {
        try await talk.linkPreview(text: text).map {
            LinkPreviewDraft(url: $0.url, title: $0.title, text: $0.text, site: $0.site, picture: $0.picture)
        }
    }
    public func sendText(roomId: Int64, text: String, replyTo: String?, preview: LinkPreviewDraft) throws -> ChatMessage {
        let p = TalkLinkPreview(url: preview.url, title: preview.title, text: preview.text, site: preview.site, picture: preview.picture)
        return Self.message(try talk.sendTextWithPreview(roomId: roomId, text: text, replyTo: replyTo, preview: p))
    }
    public func previewPicture(roomId: Int64, key: String) async throws -> URL {
        URL(fileURLWithPath: try await talk.previewPicture(roomId: roomId, key: key))
    }
    public func voicePlayed(roomId: Int64, key: String) -> Bool { talk.voicePlayed(roomId: roomId, key: key) }
    public func markVoicePlayed(roomId: Int64, key: String) {
        // A mark that could not be written shows the note as not played.
        try? talk.markVoicePlayed(roomId: roomId, key: key)
    }
    public func transcript(roomId: Int64, key: String) -> String? { talk.transcript(roomId: roomId, key: key) }
    public func keepTranscript(roomId: Int64, key: String, text: String) {
        // The cache is the transcript's only home: a failed write leaves
        // the words to be recognised again.
        try? talk.keepTranscript(roomId: roomId, key: key, text: text)
    }

    static func sticker(_ s: TalkSticker) -> PickerSticker {
        PickerSticker(stickerId: s.id, set: s.set, emoji: s.emoji, width: s.width, height: s.height, animated: s.animated,
                      sealed: s.sealed, mime: s.mime)
    }
    static func sticker(_ s: PickerSticker) -> TalkSticker {
        TalkSticker(id: s.stickerId, set: s.set, emoji: s.emoji, width: s.width, height: s.height, animated: s.animated,
                    sealed: s.sealed, mime: s.mime)
    }
    static func pack(_ p: TalkStickerPack) -> StickerPack {
        let state: StickerPack.State = switch p.state {
        case .ready: .ready
        case .fetching: .fetching
        case .failed(let reason): .failed(reason)
        }
        return StickerPack(id: p.id, title: p.title, state: state, total: p.total, stickers: p.stickers.map(sticker))
    }
    static func pack(_ p: StickerPack) -> TalkStickerPack {
        let state: TalkPackState = switch p.state {
        case .ready: .ready
        case .fetching: .fetching
        case .failed(let reason): .failed(reason: reason)
        }
        return TalkStickerPack(id: p.id, title: p.title, state: state, total: p.total, stickers: p.stickers.map(sticker))
    }
    static func gif(_ g: TalkGif) -> GifItem {
        GifItem(kind: g.kind, id: g.id, title: g.title, webp: g.webp, width: g.width, height: g.height, page: g.page,
                preview: g.preview)
    }
    static func gif(_ g: GifItem) -> TalkGif {
        TalkGif(kind: g.kind, id: g.id, title: g.title, webp: g.webp, width: g.width, height: g.height, page: g.page,
                preview: g.preview)
    }

    /// The emoji names handed to the core's search.
    private final class Names: TalkEmojiNames, @unchecked Sendable {
        private let names: @Sendable (String) -> String
        init(_ names: @escaping @Sendable (String) -> String) { self.names = names }
        func name(emoji: String) -> String { names(emoji) }
    }

    // MARK: A chat's details and tools

    public func me() -> Int64 { talk.me() }
    public func members(roomId: Int64) async throws -> [ChatMember] {
        try await talk.members(roomId: roomId).map { ChatMember(userId: $0.userId, name: $0.name, username: $0.username, owner: $0.owner, pending: $0.pending) }
    }
    public func addMembers(roomId: Int64, userIds: [Int64]) async throws { try await talk.addMembers(roomId: roomId, userIds: userIds) }
    public func removeMember(roomId: Int64, userId: Int64) async throws { try await talk.removeMember(roomId: roomId, userId: userId) }
    public func setAbout(roomId: Int64, name: String, description: String) async throws {
        try await talk.setAbout(roomId: roomId, name: name, description: description)
    }
    public func setPicture(roomId: Int64, path: String?, mime: String) async throws {
        try await talk.setPicture(roomId: roomId, path: path, mime: mime)
    }
    public func media(roomId: Int64, kind: ChatMediaKind, beforeSeq: Int64?) async throws -> [ChatMessage] {
        let k: TalkMediaKind = switch kind {
        case .media: .media
        case .file: .file
        case .voice: .voice
        }
        return try await talk.media(roomId: roomId, kind: k, beforeSeq: beforeSeq).map(Self.message)
    }
    public func find(roomId: Int64, query: String) throws -> [ChatMessage] { try talk.find(roomId: roomId, query: query).map(Self.message) }
    public func draftReply(roomId: Int64, key: String) async throws -> String { try await talk.draftReply(roomId: roomId, key: key) }
    public func timeZone() async throws -> String { try await talk.timeZone() }
    public func schedule(roomId: Int64, text: String, atMs: Int64, thread: Int64) async throws -> LaterMessage {
        Self.later(try await talk.schedule(roomId: roomId, text: text, atMs: atMs, thread: thread))
    }
    public func scheduled(roomId: Int64) async throws -> [LaterMessage] { try await talk.scheduled(roomId: roomId).map(Self.later) }
    public func editLater(roomId: Int64, id: Int64, text: String?, atMs: Int64?) async throws {
        try await talk.editLater(roomId: roomId, id: id, text: text, atMs: atMs)
    }
    public func sendLaterNow(roomId: Int64, id: Int64) async throws { try await talk.sendLaterNow(roomId: roomId, id: id) }
    public func deleteLater(roomId: Int64, id: Int64) async throws { try await talk.deleteLater(roomId: roomId, id: id) }
    private static func later(_ l: TalkLater) -> LaterMessage {
        LaterMessage(id: l.id, atMs: l.atMs, stale: l.stale, text: l.text, thread: l.thread)
    }
    public func attachment(roomId: Int64, key: String) async throws -> URL {
        URL(fileURLWithPath: try await talk.attachment(roomId: roomId, key: key))
    }
    public func leave(roomId: Int64) async throws { try await talk.leave(roomId: roomId) }
    public func deleteChat(roomId: Int64, forEveryone: Bool) async throws {
        try await talk.deleteChat(roomId: roomId, forEveryone: forEveryone)
    }

    // MARK: Pins and threads

    public func pins(roomId: Int64) throws -> [PinnedMessage] {
        try talk.pins(roomId: roomId).map { PinnedMessage(message: Self.message($0.message), pinnedBy: $0.pinnedBy, pinnedAtMs: $0.pinnedAtMs) }
    }
    public func syncPins(roomId: Int64) async throws { try await talk.syncPins(roomId: roomId) }
    public func setMessagePinned(roomId: Int64, key: String, on: Bool) async throws {
        try await talk.setMessagePinned(roomId: roomId, key: key, on: on)
    }
    public func thread(roomId: Int64, rootKey: String) throws -> [ChatMessage] {
        try talk.thread(roomId: roomId, rootKey: rootKey).map(Self.message)
    }
    public func syncThread(roomId: Int64, rootKey: String) async throws { try await talk.syncThread(roomId: roomId, rootKey: rootKey) }
    public func markThreadRead(roomId: Int64, rootKey: String) async throws {
        try await talk.markThreadRead(roomId: roomId, rootKey: rootKey)
    }
    public func sendThreadReply(roomId: Int64, rootKey: String, text: String) throws -> ChatMessage {
        Self.message(try talk.sendThreadReply(roomId: roomId, rootKey: rootKey, text: text))
    }

    // MARK: People and calls

    public func people(query: String) async throws -> [Person] { try await talk.people(query: query).map(Self.person) }
    public func savedMessages() async throws -> Int64 { try await talk.savedMessages() }
    public func openDirect(userId: Int64, standard: Bool) async throws -> Int64 {
        try await talk.openDirect(userId: userId, standard: standard)
    }
    public func createGroup(name: String, userIds: [Int64], standard: Bool) async throws -> Int64 {
        try await talk.createGroup(name: name, userIds: userIds, standard: standard)
    }
    public func startCall(roomId: Int64, video: Bool) async throws -> CallTicket {
        Self.ticket(try await talk.startCall(roomId: roomId, video: video))
    }
    public func joinCall(roomId: Int64, callId: Int64) async throws -> CallTicket {
        Self.ticket(try await talk.joinCall(roomId: roomId, callId: callId))
    }
    public func declineCall(roomId: Int64, callId: Int64) async throws {
        try await talk.declineCall(roomId: roomId, callId: callId)
    }
    public func leftCall(callId: Int64) { talk.leftCall(callId: callId) }
    public func hangUpCall(callId: Int64) async { await talk.hangUpCall(callId: callId) }
    public func breakouts(roomId: Int64, callId: Int64) async throws -> CallBreakouts {
        let p = try await talk.breakouts(roomId: roomId, callId: callId)
        return CallBreakouts(open: p.open, room: p.room, endsAt: p.endsAtMs.map { Date(timeIntervalSince1970: Double($0) / 1000) },
                             host: p.host)
    }
    public func endCall(roomId: Int64, callId: Int64) async throws -> Bool {
        try await talk.endCall(roomId: roomId, callId: callId)
    }
    public func breakoutJoin(roomId: Int64, callId: Int64, room: UInt32) async throws -> (url: String, token: String) {
        let t = try await talk.breakoutJoin(roomId: roomId, callId: callId, room: room)
        return (t.url, t.token)
    }
    public func saveBoard(roomId: Int64, board: CallBoard, picture: String, saved: String?) async throws -> String? {
        try await talk.saveBoard(roomId: roomId, board: board, picture: picture, saved: saved)
    }

    // MARK: Push

    public func registerChatPush(token: String, apnsEnvironment: String) async throws {
        try await talk.registerChatPush(token: token, apnsEnvironment: apnsEnvironment)
    }

    public func registerPush(token: String, apnsEnvironment: String) async throws {
        try await talk.registerPush(token: token, apnsEnvironment: apnsEnvironment)
    }

    /// A VoIP push's payload (its JSON) read by the core; nil for anything
    /// that is not a call push, and for a call of another account than
    /// `kept`, the one signed in. While that cannot be read it is a call.
    public static func pushedCall(payload: String, kept: KeptAccount) -> PushedCall? {
        guard !pushIsAnothers(payload: payload, kept: kept), let p = callPush(payload: payload) else { return nil }
        let state: PushedCall.State = switch p.state {
        case .ring: .ring
        case .answered: .answered
        case .end: .end
        }
        return PushedCall(roomId: p.roomId, callId: p.callId, callerName: p.callerName, video: p.video, state: state)
    }

    // MARK: The core's records as TalkKit's values

    static func key(_ s: TalkKeyState) -> KeyState {
        switch s {
        case .ready: .ready
        case .needsPasskey: .needsPasskey
        case .unavailable: .unavailable
        }
    }

    static func person(_ p: TalkPerson) -> Person { Person(userId: p.userId, name: p.name, username: p.username) }

    static func status(_ s: TalkStatus) -> MessageStatus {
        switch s {
        case .sending: .sending
        case .sent: .sent
        case .read: .read
        case .failed(let reason): .failed(reason: reason)
        }
    }

    static func kind(_ k: TalkKind) -> MessageKind {
        switch k {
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

    static func chat(_ r: TalkRoom) -> Chat {
        let roomKind: ChatKind = switch r.kind {
        case .direct: .direct
        case .group: .group
        case .own: .own
        }
        let last = r.last.map {
            Preview(senderName: $0.senderName, own: $0.own, kind: kind($0.kind), text: $0.text, durationMs: $0.durationMs,
                    status: status($0.status))
        }
        // The core lists a room's call only while it goes on.
        let call = r.call.map { CallInfo(id: $0.id, video: $0.video, startedBy: $0.startedBy, joined: $0.joined, active: true) }
        return Chat(id: r.id, kind: roomKind, name: r.name, picture: r.picture, peer: r.peer.map(person), last: last,
                    lastAtMs: r.lastAtMs, unread: r.unread, pinned: r.pinned, muted: r.muted, typing: r.typing,
                    online: r.online, call: call, members: r.members, standard: r.standard, copilot: r.copilot,
                    scheduled: r.scheduled, owner: r.owner, twin: r.twin)
    }

    static func media(_ m: TalkMedia) -> Media {
        Media(mime: m.mime, name: m.name, size: m.size, width: m.width, height: m.height)
    }

    static func body(_ b: TalkBody) -> MessageBody {
        switch b {
        case .text(let text): .text(text)
        case .photo(let m, let caption): .photo(media(m), caption: caption)
        case .video(let m, let caption): .video(media(m), caption: caption)
        case .file(let m, let caption): .file(media(m), caption: caption)
        case .voice(let m, let duration, let waveform): .voice(media(m), durationMs: duration, waveform: Array(waveform))
        case .sticker(let m): .sticker(media(m))
        case .gif(let url, let w, let h, let title): .gif(url: url, width: w, height: h, title: title)
        case .xkcd(let m, let num, let title, let alt): .xkcd(media(m), num: num, title: title, alt: alt)
        case .card(let kind, let title, let sub, let url): .card(kind: kind, title: title, sub: sub, url: url)
        case .call(let video): .call(video: video)
        case .notice(let text): .notice(text)
        case .poll(let question, let options):
            .poll(question: question,
                  options: options.map { PollOption(text: $0.text, emoji: $0.emoji, votes: $0.votes, mine: $0.mine) })
        case .deleted: .deleted
        case .waiting: .waiting
        case .unreadable: .unreadable
        }
    }

    static func message(_ m: TalkMessage) -> ChatMessage {
        ChatMessage(key: m.key, seq: m.seq, roomId: m.roomId, senderId: m.senderId, senderName: m.senderName, own: m.own,
                    bot: m.bot, guest: m.guest, refused: m.refused, sentAtMs: m.sentAtMs, body: body(m.body),
                    replyTo: m.replyTo.map { Quote(seq: $0.seq, senderName: $0.senderName, text: $0.text) },
                    reactions: m.reactions.map { Reaction(emoji: $0.emoji, count: $0.count, mine: $0.mine) },
                    status: status(m.status), edited: m.edited, canDeleteForEveryone: m.canDeleteForEveryone,
                    replies: m.replies, threadUnread: m.threadUnread, pinned: m.pinned,
                    preview: m.preview.map { LinkCard(url: $0.url, title: $0.title, text: $0.text, site: $0.site, hasPicture: $0.hasPicture) },
                    forwardedFrom: m.forwardedFrom)
    }

    static func ticket(_ j: CallJoin) -> CallTicket {
        CallTicket(callId: j.callId, roomId: j.roomId, url: j.url, token: j.token, key: Array(j.key), keyIndex: j.keyIndex,
                   video: j.video)
    }

    /// The core's observer: called from the core's threads, each report
    /// passed on in order.
    private final class Observer: TalkObserver, @unchecked Sendable {
        let events: TalkEvents
        init(_ events: TalkEvents) { self.events = events }

        func streamResumed() { events.yield(.streamResumed) }
        func roomsChanged() { events.yield(.roomsChanged) }
        func roomChanged(roomId: Int64) { events.yield(.roomChanged(roomId)) }
        func typing(roomId: Int64, names: [String]) { events.yield(.typing(roomId: roomId, names: names)) }
        func callIncoming(invite: CallInvite) {
            events.yield(.callIncoming(IncomingCall(callId: invite.callId, roomId: invite.roomId, callerId: invite.callerId,
                                                    callerName: invite.callerName, video: invite.video)))
        }
        func callChanged(roomId: Int64, callId: Int64, active: Bool) {
            events.yield(.callChanged(roomId: roomId, callId: callId, active: active))
        }
        func ringStopped(roomId: Int64, callId: Int64) {
            events.yield(.ringStopped(roomId: roomId, callId: callId))
        }
        func callKey(callId: Int64, key: Data, keyIndex: UInt32) {
            events.yield(.callKey(callId: callId, key: Array(key), keyIndex: keyIndex))
        }
        func keyState(state: TalkKeyState) { events.yield(.keyState(CoreTalk.key(state))) }
    }
}
