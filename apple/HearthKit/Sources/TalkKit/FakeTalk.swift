// The sample chats: Talk in memory, with the invented people and
// conversation of the design's mockups (design/talk-samples; the
// mockups' data.mjs), so the screens, their screenshots and the models'
// tests run with no Hearth. Used by test builds (HEARTH_TEST_TALK=samples)
// and the tests only; a release build has CoreTalk alone.

import Foundation
import HearthCore

/// Talk over the sample chats. Every change is kept in memory and told
/// through ``events`` as the core's observer would.
public final class FakeTalk: TalkService, @unchecked Sendable {
    /// The signed-in person (one's own messages).
    public static let me = Person(userId: 1, name: "Me", username: "me")

    public let events: TalkEvents
    /// A sample's file by its name in design/talk-samples ("person_ada"),
    /// from the app's bundle; nil where there are none (Linux tests).
    private let sample: @Sendable (String) -> URL?
    /// Sends settle (sending, then sent) after this long; nil leaves them
    /// sending until ``settle(roomId:)`` (the tests).
    private let settleAfter: Duration?
    // Guards the rooms and messages: the screens call from the main actor,
    // the settling sends from their own tasks.
    private let lock = NSLock()
    private var chats: [Int64: Chat]
    private var log: [Int64: [ChatMessage]]
    private var pictures: [Int64: String]
    /// Pinned messages per room: their keys and when, newest last.
    private var pinned: [Int64: [(key: String, at: Int64)]] = [:]
    /// People added to a sample chat (beyond its peer).
    private var added: [Int64: [Person]] = [:]
    /// Messages to send later per room.
    private var later: [Int64: [LaterMessage]] = [:]
    private var nextLater: Int64 = 0
    /// Thread replies by their root's key.
    private var replies: [String: [ChatMessage]] = [:]
    private var nextKey = 1000
    /// The names of files that cannot be sent (the tests).
    private var refusedFiles: Set<String> = []
    func refuse(file name: String) { lock.withLock { _ = refusedFiles.insert(name) } }

    /// The sample chats as of `now` (their times are set from it, so the
    /// list reads "09:41", "Yesterday", a weekday and a date whatever the
    /// day the screenshots are taken).
    /// `long`: also a chat of that many messages (Samples.longRoom), for
    /// the scrolling measurements; 0 for none.
    public init(now: Date = Date(), calendar: Calendar = .current, events: TalkEvents = TalkEvents(),
                settleAfter: Duration? = .milliseconds(600), long: Int = 0,
                sample: @escaping @Sendable (String) -> URL? = { _ in nil }) {
        self.events = events
        self.sample = sample
        self.settleAfter = settleAfter
        let samples = Samples(now: now, calendar: calendar)
        chats = Dictionary(uniqueKeysWithValues: samples.chats.map { ($0.id, $0) })
        log = samples.messages
        pictures = samples.pictures
        transcripts = samples.transcripts
        pinned = samples.pins.mapValues { $0.map { (key: $0, at: ChatTime.ms(now)) } }
        for (room, keys) in samples.pins {
            log[room] = log[room]?.map { keys.contains($0.key) ? $0.with(pinned: true) : $0 }
        }
        if long > 0 {
            let history = Samples.long(count: long, now: now)
            chats[Samples.longRoom] = history.chat
            log[Samples.longRoom] = history.messages
        }
    }

    /// A list of `count` chats with one message each, for the budgets.
    public init(generated count: Int, messagesPerRoom: Int = 1, now: Date = Date()) {
        events = TalkEvents()
        sample = { _ in nil }
        settleAfter = nil
        let base = ChatTime.ms(now)
        var chats: [Int64: Chat] = [:]
        var log: [Int64: [ChatMessage]] = [:]
        for i in 0..<count {
            let id = Int64(i + 1)
            let at = base - Int64(i) * 60_000
            chats[id] = Chat(id: id, kind: .direct, name: "Person \(i)", picture: 0,
                             last: Preview(kind: .text, text: "Message \(i)"), lastAtMs: at, unread: UInt32(i % 3))
            log[id] = (0..<messagesPerRoom).map { n -> ChatMessage in
                let own = n % 2 == 0
                let sentAt: Int64 = at - Int64(messagesPerRoom - n) * 30_000
                let reactions: [Reaction] = n % 10 == 0 ? [Reaction(emoji: "👍", count: 1, mine: false)] : []
                return ChatMessage(key: "g\(id)-\(n)", seq: Int64(n + 1), roomId: id, senderId: own ? 1 : 2,
                                   senderName: own ? "Me" : "Person \(i)", own: own, sentAtMs: sentAt,
                                   body: .text("Message \(n)"), reactions: reactions)
            }
        }
        self.chats = chats
        self.log = log
        pictures = [:]
    }

    // MARK: Keys

    public func keyState() -> KeyState { .ready }
    public func open() async throws -> KeyState { .ready }
    public func passkeyRequest() throws -> String { throw FakeTalkError.unsupported }
    public func unlockWithPasskey(credentialId: String, prfOutput: [UInt8]) async throws -> KeyState { .ready }
    public func start() {}
    public func stop() {}

    // MARK: Chats

    public func rooms() throws -> [Chat] {
        lock.withLock { Self.ordered(Array(chats.values)) }
    }

    public func room(id: Int64) throws -> Chat? {
        lock.withLock { chats[id] }
    }

    public func searchRooms(query: String) throws -> [Chat] {
        let q = query.trimmingCharacters(in: .whitespaces).lowercased()
        guard !q.isEmpty else { return try rooms() }
        return lock.withLock {
            Self.ordered(chats.values.filter { $0.name.lowercased().contains(q) || ($0.last?.text.lowercased().contains(q) ?? false) })
        }
    }

    public func unreadTotal() -> UInt32 {
        lock.withLock { chats.values.filter { !$0.muted }.reduce(UInt32(0)) { $0 + $1.unread } }
    }

    public func syncRooms() async throws {}

    public func picture(roomId: Int64) async -> URL? {
        guard let name = lock.withLock({ pictures[roomId] }) else { return nil }
        return sample(name)
    }

    // MARK: Messages

    public func messages(roomId: Int64, beforeSeq: Int64?, limit: UInt32) throws -> [ChatMessage] {
        let all: [ChatMessage] = lock.withLock { log[roomId] ?? [] }
        var older = all
        if let beforeSeq { older = all.filter { $0.seq != 0 && $0.seq < beforeSeq } }
        return Array(older.suffix(Int(limit)))
    }

    public func syncRoom(roomId: Int64) async throws {}
    public func loadOlder(roomId: Int64) async throws -> Bool { false }

    public func sendText(roomId: Int64, text: String, replyTo: String?) throws -> ChatMessage {
        try add(roomId: roomId, body: .text(text), replyTo: replyTo)
    }

    public func sendFile(roomId: Int64, path: String, mime: String, name: String, width: UInt32, height: UInt32,
                         caption: String, replyTo: String?) throws -> ChatMessage {
        if lock.withLock({ refusedFiles.contains(name) }) { throw FakeTalkError.noFile }
        let media = Media(mime: mime, name: name, size: 0, width: width, height: height)
        let body: MessageBody = mime.hasPrefix("image/") ? .photo(media, caption: caption)
            : mime.hasPrefix("video/") ? .video(media, caption: caption) : .file(media, caption: caption)
        return try add(roomId: roomId, body: body, replyTo: replyTo)
    }

    public func sendVoice(roomId: Int64, path: String, mime: String, durationMs: Int64, waveform: [UInt8]) throws -> ChatMessage {
        let media = Media(mime: mime, name: "Voice note", size: 0)
        return try add(roomId: roomId, body: .voice(media, durationMs: durationMs, waveform: waveform), replyTo: nil)
    }

    public func edit(roomId: Int64, key: String, text: String) throws {
        change(roomId, key) { $0.with(body: .text(text), edited: true) }
    }

    public func react(roomId: Int64, key: String, emoji: String) throws {
        change(roomId, key) { m in
            var reactions = m.reactions
            if let i = reactions.firstIndex(where: { $0.emoji == emoji }) {
                let r = reactions[i]
                let count = r.mine ? r.count - 1 : r.count + 1
                if count == 0 { reactions.remove(at: i) } else { reactions[i] = Reaction(emoji: emoji, count: count, mine: !r.mine) }
            } else {
                reactions.append(Reaction(emoji: emoji, count: 1, mine: true))
            }
            return m.with(reactions: reactions)
        }
    }

    public func delete(roomId: Int64, key: String, forEveryone: Bool) throws {
        lock.withLock { log[roomId]?.removeAll { $0.key == key } }
        events.yield(.roomChanged(roomId))
    }

    public func retry(roomId: Int64, key: String) throws {
        change(roomId, key) { $0.with(status: .sending) }
        settleLater(roomId)
    }

    public func discard(roomId: Int64, key: String) throws {
        lock.withLock { log[roomId]?.removeAll { $0.key == key } }
        events.yield(.roomChanged(roomId))
    }

    public func forward(roomId: Int64, key: String, to: [Int64]) async throws {
        guard let m = lock.withLock({ log[roomId]?.first { $0.key == key } }) else { throw FakeTalkError.noMessage }
        for target in to { _ = try add(roomId: target, body: m.body, replyTo: nil) }
    }

    public func markRead(roomId: Int64) async throws {
        lock.withLock { chats[roomId] = chats[roomId]?.with(unread: 0) }
        events.yield(.roomsChanged)
    }

    public func readVisible(roomId: Int64, seq: Int64) async throws {
        let changed = lock.withLock {
            guard let room = chats[roomId], let messages = log[roomId] else { return false }
            let later = UInt32(messages.filter { !$0.own && $0.seq > seq }.count)
            guard later < room.unread else { return false }
            chats[roomId] = room.with(unread: later)
            return true
        }
        if changed { events.yield(.roomsChanged) }
    }

    /// The chats told that the person is typing, each time.
    public var typed: [Int64] { lock.withLock { told } }
    private var told: [Int64] = []
    public func typing(roomId: Int64) { lock.withLock { told.append(roomId) } }

    public func setPinned(roomId: Int64, on: Bool) async throws {
        lock.withLock { chats[roomId] = chats[roomId]?.with(pinned: on) }
        events.yield(.roomsChanged)
    }

    public func setMuted(roomId: Int64, on: Bool) async throws {
        lock.withLock { chats[roomId] = chats[roomId]?.with(muted: on) }
        events.yield(.roomsChanged)
    }

    // MARK: A chat's details and tools

    public func me() -> Int64 { Self.me.userId }

    public func members(roomId: Int64) async throws -> [ChatMember] {
        lock.withLock {
            guard let chat = chats[roomId] else { return [] }
            let others = added[roomId] ?? (chat.peer.map { [$0] } ?? [])
            return [ChatMember(userId: Self.me.userId, name: Self.me.name, username: Self.me.username, owner: true)]
                + others.map { ChatMember(userId: $0.userId, name: $0.name, username: $0.username, owner: false) }
        }
    }

    public func addMembers(roomId: Int64, userIds: [Int64]) async throws {
        lock.withLock {
            var list = added[roomId] ?? (chats[roomId]?.peer.map { [$0] } ?? [])
            for id in userIds where !list.contains(where: { $0.userId == id }) {
                if let p = Samples.people.first(where: { $0.userId == id }) { list.append(p) }
            }
            added[roomId] = list
            chats[roomId] = chats[roomId]?.with(members: UInt32(list.count + 1))
        }
        events.yield(.roomsChanged)
    }

    public func removeMember(roomId: Int64, userId: Int64) async throws {
        lock.withLock {
            added[roomId]?.removeAll { $0.userId == userId }
            chats[roomId] = chats[roomId]?.with(members: UInt32((added[roomId]?.count ?? 0) + 1))
        }
        events.yield(.roomsChanged)
    }

    public func setAbout(roomId: Int64, name: String, description: String) async throws {
        lock.withLock { chats[roomId] = chats[roomId]?.with(name: name) }
        events.yield(.roomsChanged)
    }

    public func setPicture(roomId: Int64, path: String?, mime: String) async throws {
        lock.withLock { chats[roomId] = chats[roomId].map { $0.with(picture: path == nil ? 0 : $0.picture + 1) } }
        events.yield(.roomsChanged)
    }

    public func media(roomId: Int64, kind: ChatMediaKind, beforeSeq: Int64?) async throws -> [ChatMessage] {
        lock.withLock {
            (log[roomId] ?? []).filter { m in
                switch (kind, m.body) {
                case (.media, .photo), (.media, .video), (.file, .file), (.voice, .voice): true
                default: false
                }
            }.reversed()
        }
    }

    public func find(roomId: Int64, query: String) throws -> [ChatMessage] {
        let q = query.trimmingCharacters(in: .whitespaces)
        guard !q.isEmpty else { return [] }
        return lock.withLock { (log[roomId] ?? []).filter { $0.body.copyText?.localizedCaseInsensitiveContains(q) == true }.reversed() }
    }

    public func draftReply(roomId: Int64, key: String) async throws -> String { "Sounds good, see you then." }

    // Messages to send later, kept here as Hearth would keep them.
    public func timeZone() async throws -> String { "" }
    /// Lets a model test write on while Hearth is asked, and refuse.
    var beforeLater: (@MainActor @Sendable () async throws -> Void)?

    public func schedule(roomId: Int64, text: String, atMs: Int64, thread: Int64) async throws -> LaterMessage {
        try await beforeLater?()
        let l = lock.withLock { () -> LaterMessage in
            nextLater += 1
            let l = LaterMessage(id: nextLater, atMs: atMs, text: text, thread: thread)
            later[roomId, default: []].append(l)
            return l
        }
        laterCount(roomId)
        return l
    }

    public func scheduled(roomId: Int64) async throws -> [LaterMessage] {
        lock.withLock { (later[roomId] ?? []).sorted { $0.atMs < $1.atMs } }
    }

    public func editLater(roomId: Int64, id: Int64, text: String?, atMs: Int64?) async throws {
        try lock.withLock {
            guard let i = later[roomId]?.firstIndex(where: { $0.id == id }), let l = later[roomId]?[i] else { throw FakeTalkError.unsupported }
            later[roomId]?[i] = LaterMessage(id: l.id, atMs: atMs ?? l.atMs, text: text ?? l.text, thread: l.thread)
        }
        laterCount(roomId)
    }

    public func sendLaterNow(roomId: Int64, id: Int64) async throws {
        let l = try lock.withLock { () -> LaterMessage in
            guard let l = later[roomId]?.first(where: { $0.id == id }) else { throw FakeTalkError.unsupported }
            later[roomId]?.removeAll { $0.id == id }
            return l
        }
        _ = try sendText(roomId: roomId, text: l.text, replyTo: nil)
        laterCount(roomId)
    }

    public func deleteLater(roomId: Int64, id: Int64) async throws {
        lock.withLock { later[roomId]?.removeAll { $0.id == id } }
        laterCount(roomId)
    }

    private func laterCount(_ roomId: Int64) {
        lock.withLock { chats[roomId] = chats[roomId]?.with(scheduled: UInt32(later[roomId]?.count ?? 0)) }
        events.yield(.roomsChanged)
        events.yield(.roomChanged(roomId))
    }

    public func leave(roomId: Int64) async throws {
        try lock.withLock {
            guard chats[roomId]?.kind == .group else { throw FakeTalkError.unsupported }
            chats[roomId] = nil
            log[roomId] = nil
        }
        events.yield(.roomsChanged)
    }

    public func deleteChat(roomId: Int64, forEveryone: Bool) async throws {
        try lock.withLock {
            guard !forEveryone || chats[roomId]?.owner == true else { throw FakeTalkError.unsupported }
            chats[roomId] = nil
            log[roomId] = nil
        }
        events.yield(.roomsChanged)
    }

    public func pins(roomId: Int64) throws -> [PinnedMessage] {
        lock.withLock {
            (pinned[roomId] ?? []).reversed().compactMap { p in
                log[roomId]?.first { $0.key == p.key && $0.body != .deleted }
                    .map { PinnedMessage(message: $0, pinnedBy: Self.me.name, pinnedAtMs: p.at) }
            }
        }
    }

    public func syncPins(roomId: Int64) async throws {}

    public func setMessagePinned(roomId: Int64, key: String, on: Bool) async throws {
        lock.withLock {
            pinned[roomId, default: []].removeAll { $0.key == key }
            if on { pinned[roomId, default: []].append((key, ChatTime.ms(Date()))) }
        }
        change(roomId, key) { $0.with(pinned: on) }
    }

    public func thread(roomId: Int64, rootKey: String) throws -> [ChatMessage] {
        lock.withLock {
            guard let root = log[roomId]?.first(where: { $0.key == rootKey }) else { return [] }
            return [root] + (replies[rootKey] ?? [])
        }
    }

    public func syncThread(roomId: Int64, rootKey: String) async throws {}
    public func markThreadRead(roomId: Int64, rootKey: String) async throws {}

    public func sendThreadReply(roomId: Int64, rootKey: String, text: String) throws -> ChatMessage {
        let (reply, count): (ChatMessage, Int) = lock.withLock {
            nextKey += 1
            let m = ChatMessage(key: "local-\(nextKey)", seq: Int64(nextKey), roomId: roomId, senderId: Self.me.userId,
                                senderName: Self.me.name, own: true, sentAtMs: ChatTime.ms(Date()), body: .text(text),
                                canDeleteForEveryone: true)
            replies[rootKey, default: []].append(m)
            return (m, replies[rootKey]!.count)
        }
        change(roomId, rootKey) { $0.with(replies: UInt32(count)) }
        return reply
    }

    public func attachment(roomId: Int64, key: String) async throws -> URL {
        if let m = lock.withLock({ log[roomId]?.first { $0.key == key } }), case .gif(let url, _, _, _) = m.body {
            return try await gifPicture(url: url)
        }
        guard let m = lock.withLock({ log[roomId]?.first { $0.key == key } }),
              let name = Samples.mediaSample(m.body), let url = sample(name) else { throw FakeTalkError.noFile }
        return url
    }

    // MARK: People and calls

    public func people(query: String) async throws -> [Person] {
        let q = query.lowercased()
        return Samples.people.filter { q.isEmpty || $0.name.lowercased().contains(q) }
    }

    /// The sample chat with the person; the samples make no new ones, so
    /// the kind asked for is not used.
    public func openDirect(userId: Int64, standard: Bool) async throws -> Int64 {
        guard let chat = lock.withLock({ chats.values.first { $0.peer?.userId == userId } }) else { throw FakeTalkError.noMessage }
        return chat.id
    }

    public func savedMessages() async throws -> Int64 {
        let id = lock.withLock {
            if let chat = chats.values.first(where: { $0.kind == .own }) { return chat.id }
            let id = (chats.keys.max() ?? 0) + 1
            chats[id] = Chat(id: id, kind: .own, name: "Saved Messages", picture: 0, last: nil,
                             lastAtMs: ChatTime.ms(Date()), members: 1)
            log[id] = []
            return id
        }
        events.yield(.roomsChanged)
        return id
    }

    /// A new group in memory, of the kind asked, empty, at the list's top.
    public func createGroup(name: String, userIds: [Int64], standard: Bool) async throws -> Int64 {
        let id = lock.withLock {
            let id = (chats.keys.max() ?? 0) + 1
            chats[id] = Chat(id: id, kind: .group, name: name, picture: 0, last: nil, lastAtMs: ChatTime.ms(Date()),
                             members: UInt32(userIds.count + 1), standard: standard)
            log[id] = []
            return id
        }
        events.yield(.roomsChanged)
        return id
    }

    /// Lets a model test deliver a hang-up or a remote end during setup.
    var beforeTicket: (@MainActor @Sendable () async -> Void)?
    /// Hearth's refusal of a join (the tests).
    var refusal: (any Error)?

    public func startCall(roomId: Int64, video: Bool) async throws -> CallTicket {
        await beforeTicket?()
        return CallTicket(callId: 900 + roomId, roomId: roomId, url: "sample://call", token: "", key: Array(repeating: 7, count: 32),
                          keyIndex: 0, video: video)
    }

    public func joinCall(roomId: Int64, callId: Int64) async throws -> CallTicket {
        await beforeTicket?()
        if let refusal { throw refusal }
        return CallTicket(callId: callId, roomId: roomId, url: "sample://call", token: "", key: Array(repeating: 7, count: 32),
                          keyIndex: 0, video: false)
    }

    public func declineCall(roomId: Int64, callId: Int64) async throws {}
    /// The calls left without hanging up (ended, lost), in order.
    public private(set) var left: [Int64] = []
    public func leftCall(callId: Int64) { left.append(callId) }
    /// The calls hung up, in order.
    public private(set) var hungUp: [Int64] = []
    public func hangUpCall(callId: Int64) async { hungUp.append(callId) }

    /// The breakout room a sample call places this person in (0: never
    /// split): test builds set it (HEARTH_TEST_BREAKOUT), and so do tests.
    public var breakoutRoom: UInt32 = 0

    /// Whether Hearth lets this person end a sample call for everyone (a
    /// sample call's person hosts it, as its starter would); the calls
    /// ended so, in order.
    public var mayEndCalls = true
    public private(set) var endedForAll: [Int64] = []

    public func breakouts(roomId: Int64, callId: Int64) async throws -> CallBreakouts {
        breakoutRoom == 0 ? CallBreakouts(open: false, room: 0, endsAt: nil, host: mayEndCalls)
            : CallBreakouts(open: true, room: breakoutRoom, endsAt: Date().addingTimeInterval(300), host: mayEndCalls)
    }

    /// What End for everyone fails with (the tests).
    var endFails: (any Error)?

    public func endCall(roomId: Int64, callId: Int64) async throws -> Bool {
        if let endFails { throw endFails }
        guard mayEndCalls else { return false }
        endedForAll.append(callId)
        return true
    }

    public func breakoutJoin(roomId: Int64, callId: Int64, room: UInt32) async throws -> (url: String, token: String) {
        ("sample://call-r\(room)", "")
    }

    /// What each Save of a board went over, in order (the tests read them).
    public private(set) var boardsSaved: [String?] = []
    /// The board's card in the chat, once: a later Save goes over it.
    public func saveBoard(roomId: Int64, board: CallBoard, picture: String, saved: String?) async throws -> String? {
        guard FileManager.default.fileExists(atPath: picture) else { throw FakeTalkError.noFile }
        boardsSaved.append(saved)
        if saved == nil {
            _ = try add(roomId: roomId, body: .card(kind: "sketch", title: "Whiteboard", sub: "12 KB", url: "/files/id/77"), replyTo: nil)
        }
        return "/Talk/Whiteboard.excalidraw.png"
    }

    /// The push tokens registered, in order (the tests read them).
    public private(set) var pushTokens: [String] = []
    /// The alert tokens registered for notifications of new messages.
    public private(set) var chatTokens: [String] = []
    public func registerChatPush(token: String, apnsEnvironment: String) async throws {
        lock.withLock { chatTokens.append("\(apnsEnvironment):\(token)") }
    }
    public func registerPush(token: String, apnsEnvironment: String) async throws {
        lock.withLock { pushTokens.append("\(apnsEnvironment):\(token)") }
    }

    // MARK: The composer's picker

    /// The sample picker: one pack of the samples' stickers (the wave
    /// moves), an admin's pack of one, GIFs on with two moving samples.
    public static let samplePacks = [
        StickerPack(id: 12, title: "Sunny days", total: 3, stickers: [
            PickerSticker(stickerId: 301, set: 12, emoji: "☀️", width: 384, height: 384, mime: "image/png"),
            PickerSticker(stickerId: 302, set: 12, emoji: "👋", animated: true),
            PickerSticker(stickerId: 303, set: 12, emoji: "❤️"),
        ]),
        StickerPack(id: 5, title: "Team", total: 1, stickers: [
            PickerSticker(stickerId: 9, set: 5, emoji: "Love", sealed: true),
        ]),
    ]
    static let sampleGifs = [
        GifItem(kind: "gif", id: "sample-bars", title: "Dancing bars", webp: "https://media.giphy.com/media/sample-bars/200.webp",
                width: 356, height: 200, page: "", preview: "https://media.giphy.com/media/sample-bars/100.webp"),
        GifItem(kind: "gif", id: "sample-ball", title: "Bouncing ball", webp: "https://media.giphy.com/media/sample-ball/200.webp",
                width: 270, height: 200, page: "", preview: "https://media.giphy.com/media/sample-ball/100.webp"),
    ]
    static let sampleComics = [
        Comic(num: 1, title: "Sample comic", alt: "A comic of the samples"),
        Comic(num: 2, title: "Another sample", alt: "Its alt text"),
    ]
    /// The samples' emoji in words, as the system's names would give.
    static let emojiNames = ["☀️": "BLACK SUN WITH RAYS", "👋": "WAVING HAND SIGN", "❤️": "HEAVY BLACK HEART"]
    private var recentStickers: [PickerSticker] = []
    private var transcripts: [String: String] = [:]

    public func stickerPicker() async throws -> StickerPicker {
        lock.withLock { StickerPicker(packs: Self.samplePacks, recent: recentStickers, gifs: true) }
    }

    public func stickerPicture(_ sticker: PickerSticker, still: Bool) async throws -> URL {
        guard let url = sample(Self.stickerSample(sticker.stickerId)) else { throw FakeTalkError.noFile }
        return url
    }

    public func sendSticker(roomId: Int64, _ sticker: PickerSticker) async throws -> ChatMessage {
        lock.withLock { recentStickers = [sticker] + recentStickers.filter { $0.id != sticker.id } }
        let media = Media(mime: sticker.mime, name: Self.stickerSample(sticker.stickerId), size: 0, width: sticker.width,
                          height: sticker.height)
        return try add(roomId: roomId, body: .sticker(media), replyTo: nil)
    }

    public func searchStickers(_ packs: [StickerPack], query: String) -> [PickerSticker] {
        let q = query.trimmingCharacters(in: .whitespaces).lowercased()
        guard !q.isEmpty else { return packs.flatMap(\.stickers) }
        return packs.flatMap { p in
            p.stickers.filter { s in
                p.title.lowercased().contains(q) || s.emoji.lowercased().contains(q)
                    || (Self.emojiNames[s.emoji] ?? "").lowercased().split(separator: " ").contains { $0.hasPrefix(q) }
            }
        }
    }

    public func gifSearch(kind: GifItem.Kind, query: String) async throws -> [GifItem] {
        let q = query.trimmingCharacters(in: .whitespaces).lowercased()
        return Self.sampleGifs.filter { q.isEmpty || $0.title.lowercased().contains(q) }
    }

    public func gifPicture(url: String) async throws -> URL {
        let name = url.contains("sample-bars") ? "gif_bars.webp" : "gif_ball.webp"
        guard let file = sample(name) else { throw FakeTalkError.noFile }
        return file
    }

    public func sendGif(roomId: Int64, _ gif: GifItem) throws -> ChatMessage {
        try add(roomId: roomId, body: .gif(url: gif.webp, width: gif.width, height: gif.height, title: gif.title), replyTo: nil)
    }

    public func xkcd(query: String) async throws -> [Comic] {
        let q = query.trimmingCharacters(in: .whitespaces).lowercased()
        return Self.sampleComics.filter { "\($0.num)" == q || $0.title.lowercased().contains(q) }
    }

    public func sendXkcd(roomId: Int64, _ comic: Comic) async throws -> ChatMessage {
        let media = Media(mime: "image/png", name: "scene_city", size: 0, width: 740, height: 400)
        return try add(roomId: roomId, body: .xkcd(media, num: comic.num, title: comic.title, alt: comic.alt), replyTo: nil)
    }

    /// The samples' page: any https link previews as the hike's page.
    public func linkPreview(text: String) async throws -> LinkPreviewDraft? {
        guard text.contains("https://") else { return nil }
        let url = text.split(separator: " ").first { $0.hasPrefix("https://") }.map(String.init) ?? ""
        return LinkPreviewDraft(url: url, title: "Kinder Scout", text: "The Peak District's highest point, 636 m, a moorland plateau.",
                                site: "Wikipedia", picture: sample("scene_mountains")?.path)
    }

    public func sendText(roomId: Int64, text: String, replyTo: String?, preview: LinkPreviewDraft) throws -> ChatMessage {
        let m = try add(roomId: roomId, body: .text(text), replyTo: replyTo)
        let card = LinkCard(url: preview.url, title: preview.title, text: preview.text, site: preview.site, hasPicture: preview.picture != nil)
        let withCard = ChatMessage(key: m.key, seq: m.seq, roomId: m.roomId, senderId: m.senderId, senderName: m.senderName, own: m.own,
                                   sentAtMs: m.sentAtMs, body: m.body, replyTo: m.replyTo, status: m.status,
                                   canDeleteForEveryone: m.canDeleteForEveryone, preview: card)
        change(roomId, m.key) { _ in withCard }
        return withCard
    }

    public func previewPicture(roomId: Int64, key: String) async throws -> URL {
        guard let url = sample("scene_mountains") else { throw FakeTalkError.noFile }
        return url
    }

    private var played: Set<String> = []
    public func voicePlayed(roomId: Int64, key: String) -> Bool {
        lock.withLock { played.contains("\(roomId)/\(key)") }
    }
    public func markVoicePlayed(roomId: Int64, key: String) {
        lock.withLock { _ = played.insert("\(roomId)/\(key)") }
    }

    public func transcript(roomId: Int64, key: String) -> String? {
        lock.withLock { transcripts["\(roomId)/\(key)"] }
    }

    public func keepTranscript(roomId: Int64, key: String, text: String) {
        lock.withLock { transcripts["\(roomId)/\(key)"] = text }
    }

    /// A sample sticker's picture file.
    static func stickerSample(_ id: Int64) -> String {
        switch id {
        case 302: "sticker_wave.webp"
        case 303, 9: "sticker_heart.webp"
        default: "sticker_sun"
        }
    }

    // MARK: Test controls

    /// Settles every send of the room (sending becomes sent), as Hearth's
    /// answer would.
    public func settle(roomId: Int64) {
        lock.withLock {
            var seq = log[roomId]?.map(\.seq).max() ?? 0
            log[roomId] = log[roomId]?.map { m in
                guard m.status == .sending else { return m }
                seq += 1
                return m.with(status: .sent, seq: seq)
            }
        }
        events.yield(.roomChanged(roomId))
    }

    // MARK: Internals

    /// Pinned first, then the newest.
    private static func ordered(_ chats: [Chat]) -> [Chat] {
        chats.sorted { a, b in a.pinned != b.pinned ? a.pinned : (a.lastAtMs != b.lastAtMs ? a.lastAtMs > b.lastAtMs : a.id < b.id) }
    }

    private func add(roomId: Int64, body: MessageBody, replyTo: String?) throws -> ChatMessage {
        let message: ChatMessage = try lock.withLock {
            guard chats[roomId] != nil else { throw FakeTalkError.noRoom }
            nextKey += 1
            let quote = replyTo.flatMap { key in log[roomId]?.first { $0.key == key } }
                .map { Quote(seq: $0.seq, senderName: $0.senderName, text: $0.summary) }
            let now = ChatTime.ms(Date())
            let m = ChatMessage(key: "local-\(nextKey)", seq: 0, roomId: roomId, senderId: Self.me.userId, senderName: Self.me.name,
                                own: true, sentAtMs: now, body: body, replyTo: quote, status: .sending, canDeleteForEveryone: true)
            log[roomId, default: []].append(m)
            chats[roomId] = chats[roomId]?.with(last: Preview(own: true, kind: body.kind, text: m.summary, status: .sending),
                                                lastAtMs: now)
            return m
        }
        events.yield(.roomsChanged)
        settleLater(roomId)
        return message
    }

    private func settleLater(_ roomId: Int64) {
        guard let settleAfter else { return }
        Task { [weak self] in
            try? await Task.sleep(for: settleAfter)
            self?.settle(roomId: roomId)
        }
    }

    private func change(_ roomId: Int64, _ key: String, _ edit: (ChatMessage) -> ChatMessage) {
        lock.withLock {
            guard let i = log[roomId]?.firstIndex(where: { $0.key == key }) else { return }
            log[roomId]![i] = edit(log[roomId]![i])
        }
        events.yield(.roomChanged(roomId))
    }
}

/// The sample service cannot do this.
public enum FakeTalkError: Error {
    case unsupported, noRoom, noMessage, noFile
}

/// The mockups' sample content (design/talk-samples; Maintainer compares the
/// design, not the words). Room ids are chosen so the initials' tones
/// match the mockups (Initials.tone).
struct Samples {
    static let ada = Person(userId: 11, name: "Ada Okafor", username: "ada")
    static let people: [Person] = [
        ada, Person(userId: 12, name: "Grace Bello", username: "grace"), Person(userId: 13, name: "Sam Adeyemi", username: "sam"),
        Person(userId: 14, name: "Ngozi Eze", username: "ngozi"), Person(userId: 15, name: "Tunde Bakare", username: "tunde"),
        Person(userId: 16, name: "Chidi Obi", username: "chidi"), Person(userId: 17, name: "Bisi Lawal", username: "bisi"),
        Person(userId: 18, name: "Mum", username: "mum"),
    ]
    /// The open chat's id (Ada).
    static let adaRoom: Int64 = 5

    let chats: [Chat]
    let messages: [Int64: [ChatMessage]]
    let pictures: [Int64: String] = [1: "scene_park", 5: "person_ada", 9: "person_grace", 13: "person_ngozi",
                                     17: "scene_football", 25: "person_tunde"]

    init(now: Date, calendar: Calendar) {
        let today = calendar.startOfDay(for: now)
        func at(_ daysAgo: Int, _ h: Int, _ m: Int) -> Int64 {
            let day = calendar.date(byAdding: .day, value: -daysAgo, to: today)!
            return ChatTime.ms(calendar.date(bySettingHour: h, minute: m, second: 0, of: day)!)
        }
        func person(_ id: Int64) -> Person { Self.people.first { $0.userId == id }! }
        chats = [
            Chat(id: 1, kind: .group, name: "Family", picture: 1,
                 last: Preview(senderName: "Mum", kind: .text, text: "Sunday lunch at ours, 1pm 🍲"), lastAtMs: at(0, 9, 41),
                 unread: 3, pinned: true, members: 5),
            Chat(id: Self.adaRoom, kind: .direct, name: "Ada Okafor", picture: 1, peer: Self.ada,
                 last: Preview(own: true, kind: .text, text: "See you at 6 then", status: .sent), lastAtMs: at(0, 9, 38),
                 pinned: true, online: true),
            Chat(id: 2, kind: .group, name: "Design team", picture: 0,
                 last: Preview(senderName: "Tunde", kind: .photo, text: "Photo"), lastAtMs: at(0, 9, 20), unread: 12,
                 pinned: true, muted: true, members: 6),
            Chat(id: 9, kind: .direct, name: "Grace Bello", picture: 1, peer: person(12),
                 last: Preview(kind: .voice, text: "0:42", durationMs: 42_000), lastAtMs: at(0, 8, 55), unread: 1),
            Chat(id: 4, kind: .direct, name: "Sam Adeyemi", picture: 0, peer: person(13),
                 last: Preview(kind: .text, text: "On my way"), lastAtMs: at(0, 8, 31), typing: ["Sam"]),
            Chat(id: 13, kind: .direct, name: "Ngozi Eze", picture: 1, peer: person(14),
                 last: Preview(own: true, kind: .text, text: "Thanks, I'll bring the speaker", status: .read), lastAtMs: at(1, 19, 2)),
            Chat(id: 17, kind: .group, name: "Five-a-side", picture: 1,
                 last: Preview(senderName: "Sam", kind: .text, text: "Pitch booked for Thursday 7pm"), lastAtMs: at(1, 18, 40),
                 muted: true, members: 10),
            Chat(id: 21, kind: .direct, name: "Chidi Obi", picture: 0, peer: person(16),
                 last: Preview(kind: .sticker, text: "Sticker"), lastAtMs: at(3, 12, 0)),
            Chat(id: 7, kind: .direct, name: "Bisi Lawal", picture: 0, peer: person(17),
                 last: Preview(kind: .file, text: "Holiday budget.xlsx"), lastAtMs: at(4, 16, 10)),
            Chat(id: 25, kind: .direct, name: "Tunde Bakare", picture: 1, peer: person(15),
                 last: Preview(own: true, kind: .text, text: "Ok, I’ll call you later", status: .read), lastAtMs: at(8, 17, 30)),
            // A group that holds one of everything a chat draws (below).
            Chat(id: Self.tripRoom, kind: .group, name: "Weekend trip", picture: 0,
                 last: Preview(own: true, kind: .text, text: Self.tripLast, status: .sent), lastAtMs: at(2, 8, 23), members: 4),
        ]
        let me = FakeTalk.me
        func msg(_ key: String, _ seq: Int64, _ room: Int64, from: Person, _ at: Int64, _ body: MessageBody,
                 reply: Quote? = nil, reactions: [Reaction] = [], status: MessageStatus = .sent) -> ChatMessage {
            ChatMessage(key: key, seq: seq, roomId: room, senderId: from.userId, senderName: from.name, own: from == me,
                        sentAtMs: at, body: body, replyTo: reply, reactions: reactions, status: status,
                        canDeleteForEveryone: from == me)
        }
        let sunset = Media(mime: "image/png", name: "sunset.png", size: 120_000, width: 640, height: 640)
        let sun = Media(mime: "image/png", name: "sticker.png", size: 30_000, width: 384, height: 384)
        let voice = Media(mime: "audio/mp4", name: "Voice note.m4a", size: 40_000)
        let ada = Self.ada
        var messages: [Int64: [ChatMessage]] = [
            Self.adaRoom: [
                msg("a1", 1, 5, from: ada, at(1, 21, 14), .text("Did you get the photos from Saturday?")),
                msg("a2", 2, 5, from: me, at(1, 21, 15), .text("Not yet! Send them over 🙌"), status: .read),
                msg("a3", 3, 5, from: ada, at(1, 21, 20), .photo(sunset, caption: "Lekki at sunset")),
                msg("a4", 4, 5, from: me, at(0, 9, 5), .text("Beautiful! We should go back before Christmas"),
                    reply: Quote(seq: 3, senderName: "Ada Okafor", text: "Lekki at sunset"),
                    reactions: [Reaction(emoji: "❤️", count: 1, mine: false)], status: .read),
                msg("a5", 5, 5, from: ada, at(0, 9, 7), .voice(voice, durationMs: 23_000, waveform: Self.waveform())),
                msg("a6", 6, 5, from: ada, at(0, 9, 7), .sticker(sun)),
                // A GIF, a message forwarded from elsewhere and a link with
                // its preview, as the sender's device made it.
                msg("a9", 7, 5, from: ada, at(0, 9, 20),
                    .gif(url: "https://media.giphy.com/media/sample-ball/200.webp", width: 270, height: 200, title: "Bouncing ball")),
                ChatMessage(key: "a10", seq: 8, roomId: 5, senderId: ada.userId, senderName: ada.name, own: false, sentAtMs: at(0, 9, 21),
                            body: .text("Edale car park fills by 9:30 on Saturdays."), forwardedFrom: "Peak Rangers"),
                ChatMessage(key: "a11", seq: 9, roomId: 5, senderId: ada.userId, senderName: ada.name, own: false, sentAtMs: at(0, 9, 22),
                            body: .text("https://en.wikipedia.org/wiki/Kinder_Scout"),
                            preview: LinkCard(url: "https://en.wikipedia.org/wiki/Kinder_Scout", title: "Kinder Scout",
                                              text: "The Peak District's highest point, 636 m, a moorland plateau.",
                                              site: "Wikipedia", hasPicture: true)),
                msg("a7", 10, 5, from: me, at(0, 9, 36), .text("I’ll bring the cool box"), status: .read),
                msg("a8", 11, 5, from: me, at(0, 9, 38), .text("See you at 6 then"), status: .sent),
            ],
        ]
        // Every other chat holds its last message, so each opens to
        // something.
        // Weekend trip: runs of one sender (the name once, the tail and
        // the picture at the run's foot), a reply, a card, a call, each
        // kind of Markdown, a pinned message, over two days.
        let (grace, sam, tunde) = (person(12), person(13), person(15))
        let trip = Self.tripRoom
        messages[trip] = [
            msg("w1", 1, trip, from: grace, at(3, 18, 2), .text("Who is driving on Saturday?")),
            msg("w2", 2, trip, from: grace, at(3, 18, 2), .text("We need **two cars** for the seven of us.")),
            msg("w3", 3, trip, from: sam, at(3, 18, 5), .text("I can take four."),
                reply: Quote(seq: 1, senderName: "Grace Bello", text: "Who is driving on Saturday?")),
            msg("w4", 4, trip, from: me, at(3, 18, 6),
                .card(kind: "file", title: "Trip budget.xlsx", sub: "Files · shared with Weekend trip", url: "/files/42"), status: .read),
            msg("w5", 5, trip, from: me, at(3, 18, 7), .text("The budget so far, add what you spend."), status: .read),
            msg("w6", 6, trip, from: tunde, at(3, 18, 20), .call(video: false)),
            msg("w7", 7, trip, from: tunde, at(2, 8, 10), .text(Self.tripPlan)),
            msg("w8", 8, trip, from: me, at(2, 8, 12),
                .text("> Leave at 7:30\n\nToo early for me. The road works are on https://example.org/roads/a1_(north), have a look."),
                status: .read),
            msg("w9", 9, trip, from: grace, at(2, 8, 15),
                .text("| Car | Driver | Seats |\n|:--|:--|--:|\n| Blue | Sam | 4 |\n| Grey | Tunde | 3 |")),
            msg("w10", 10, trip, from: sam, at(2, 8, 20),
                .text("For the sheet:\n```\n=SUM(B2:B8) / COUNT(B2:B8)\n```\nPaste it in `C9`.")),
            msg("w11", 11, trip, from: me, at(2, 8, 22), .text("Perfect, thanks!"), status: .read),
            msg("w12", 12, trip, from: me, at(2, 8, 23), .text(Self.tripLast), status: .sent),
        ]
        for chat in chats where chat.id != Self.adaRoom && chat.id != Self.tripRoom {
            guard let last = chat.last else { continue }
            let from = last.own ? me : (chat.peer ?? Self.people.first { $0.name.hasPrefix(last.senderName ?? "") } ?? Person(userId: 99, name: last.senderName ?? chat.name, username: ""))
            let body: MessageBody = switch last.kind {
            case .voice: .voice(voice, durationMs: last.durationMs, waveform: Self.waveform(seed: 11))
            case .sticker: .sticker(sun)
            case .file: .file(Media(mime: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", name: last.text, size: 18_400), caption: "")
            case .photo: .photo(Media(mime: "image/png", name: "food.png", size: 90_000, width: 640, height: 640), caption: "")
            default: .text(last.text)
            }
            messages[chat.id] = [msg("c\(chat.id)", 1, chat.id, from: from, chat.lastAtMs, body, status: last.status)]
        }
        // Grace's two voice notes back to back: a run that plays on.
        if let last = messages[9]?.first {
            messages[9] = [msg("c9a", 1, 9, from: person(12), last.sentAtMs - 60_000,
                               .voice(voice, durationMs: 2_000, waveform: Self.waveform(seed: 5))),
                           msg("c9", 2, 9, from: person(12), last.sentAtMs, last.body)]
        }
        // Tunde's chat: a call, three voice notes back to back (one with
        // no words heard, kept from before), the next day's pill and two
        // calls before the last message: the lines of different heights
        // that once drew over one another as their words came.
        if let last = messages[25]?.first {
            func voiceNote(_ ms: Int64, seed: Int) -> MessageBody { .voice(voice, durationMs: ms, waveform: Self.waveform(seed: seed)) }
            messages[25] = [
                msg("t1", 1, 25, from: me, at(9, 22, 13), .call(video: false), status: .read),
                msg("t2", 2, 25, from: me, at(9, 22, 14), voiceNote(1_000, seed: 3), status: .read),
                msg("t3", 3, 25, from: me, at(9, 22, 14), voiceNote(1_000, seed: 7), status: .read),
                msg("t4", 4, 25, from: me, at(9, 22, 14), voiceNote(5_000, seed: 9), status: .read),
                msg("t5", 5, 25, from: me, at(8, 17, 24), .call(video: false), status: .read),
                msg("t6", 6, 25, from: me, at(8, 17, 26), .call(video: false), status: .read),
                last.with(seq: 7),
            ]
        }
        // The Design team's chat also holds links as people send them (a
        // short one, a tracking link of over 300 characters, one inside a
        // sentence, mail and telephone, names with underscores, a long
        // word with no break), before its last message.
        let linked: [(Person, String)] = [
            (tunde, "https://example.com/guide"),
            (me, Self.longLink),
            (tunde, "The notes are at https://example.com/wiki/Trip_(2026)?tab=plan&day=2, have a look."),
            (me, "Write to mailto:ada@example.com or see www.example.org/contact."),
            (tunde, "Rename trip_plan_final_v2.txt to trip_plan.txt, not __draft__"),
            (me, String(repeating: "0123456789abcdef", count: 8)),
            (tunde, "Call tel:+234-800-555-0100"),
        ]
        messages[Self.linksRoom]?.insert(contentsOf: linked.enumerated().map { i, m in
            msg("l\(i + 1)", Int64(i + 1), Self.linksRoom, from: m.0, at(0, 9, 10 + i), .text(m.1), status: .read)
        }, at: 0)
        if let last = messages[Self.linksRoom]?.last {
            messages[Self.linksRoom]?[linked.count] = last.with(seq: Int64(linked.count + 1))
        }
        self.messages = messages
    }

    /// The group that holds one of everything a chat draws.
    static let tripRoom: Int64 = 33
    /// Its pinned message: headings, a numbered list, struck words, tasks.
    static let tripPlan = "## Plan\n1. Leave at *7:30*\n2. Breakfast in ~~Ibadan~~ Abeokuta\n3. There by **noon**\n\n- [x] Fuel\n- [ ] Snacks"
    /// Its last message: long enough for two lines of the chat list.
    static let tripLast = "See you all on Saturday. I will bring the cool box, the speaker and the big umbrella."
    /// The messages pinned from the start, per room.
    let pins: [Int64: [String]] = [Samples.tripRoom: ["w7"]]
    /// Voice notes' words kept on the device from the start, by
    /// "room/key" (FakeTalk.transcript): Tunde's last voice note, where
    /// none were heard.
    let transcripts: [String: String] = ["25/t4": ""]

    /// The long chat's id (FakeTalk's `long`).
    static let longRoom: Int64 = 40

    /// A chat of `count` messages between two people, three minutes
    /// apart: runs of one to three, words of every length, now and then a
    /// reply, a list or code, so its rows are as uneven as a real chat's.
    static func long(count: Int, now: Date) -> (chat: Chat, messages: [ChatMessage]) {
        let other = Person(userId: 41, name: "Kemi Alabi", username: "kemi")
        let base = ChatTime.ms(now) - Int64(count) * 180_000
        let words = ["Yes", "On my way", "Did the parcel come? The tracking page says it was left with a neighbour this morning.",
                     "Call me when you are free", "That works for me, let us say half past four outside the main gate, and bring the forms.",
                     "Thanks!", "I will check and tell you tonight"]
        let messages = (0..<count).map { n -> ChatMessage in
            // Runs of one to three messages.
            let own = (n / 3 + n / 7) % 2 == 0
            let text: String
            switch n % 40 {
            case 13: text = "To bring:\n- **water**\n- the *blue* folder\n- chargers"
            case 27: text = "Run this:\n```\nrsync -a notes/ backup/notes/\n```"
            default: text = "\(words[n % words.count]) (\(n))"
            }
            let reply = n % 25 == 24 ? Quote(seq: Int64(n), senderName: own ? other.name : FakeTalk.me.name, text: "\(words[(n - 1) % words.count]) (\(n - 1))") : nil
            return ChatMessage(key: "h\(n)", seq: Int64(n + 1), roomId: longRoom, senderId: own ? FakeTalk.me.userId : other.userId,
                               senderName: own ? FakeTalk.me.name : other.name, own: own, sentAtMs: base + Int64(n) * 180_000,
                               body: .text(text), replyTo: reply, status: own ? .read : .sent, canDeleteForEveryone: own)
        }
        let chat = Chat(id: longRoom, kind: .direct, name: other.name, picture: 0, peer: other,
                        last: Preview(own: messages.last?.own ?? false, kind: .text, text: messages.last?.summary ?? "", status: .read),
                        lastAtMs: messages.last?.sentAtMs ?? base)
        return (chat, messages)
    }

    /// The chat that also holds the sample links (Design team).
    static let linksRoom: Int64 = 2
    /// A tracking link of over 300 characters, as newsletters send them.
    static let longLink = "https://shop.example.com/track/click?utm_source=newsletter&utm_medium=email&utm_campaign=december&recipient="
        + String(repeating: "4f9a1c7e2b", count: 18) + "&redirect=https%3A%2F%2Fexample.com%2Foffers%2Fwinter&sig=9f8e7d6c5b4a"

    /// The sample file an attachment shows.
    static func mediaSample(_ body: MessageBody) -> String? {
        switch body {
        case .photo(let m, _): m.name == "food.png" ? "scene_food" : "scene_sunset"
        case .sticker(let m): m.name.hasPrefix("sticker_") ? m.name : "sticker_sun"
        case .xkcd(let m, _, _, _): m.name
        case .voice: "voice_sample.wav"
        default: nil
        }
    }

    /// The mockups' voice-note waveform (data.mjs, waveform()): a
    /// repeatable envelope, 48 bars scaled to 0...255 as Hearth sends them.
    static func waveform(count: Int = 48, seed: Int = 7) -> [UInt8] {
        var x = seed
        return (0..<count).map { i in
            x = (x * 9301 + 49297) % 233_280
            let r = Double(x) / 233_280
            let env = 0.35 + 0.65 * sin(Double.pi * Double(i + 1) / Double(count + 1))
            let v = max(0.14, min(1, env * (0.45 + r * 0.75)))
            return UInt8((v * 255).rounded())
        }
    }
}
