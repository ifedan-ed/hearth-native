// One chat: its messages grouped for drawing (day separators, runs of one
// sender), the draft and the reply being written, and what a long press
// or a swipe on a bubble does.

import Foundation
import HearthKit
import Observation

/// A line of the chat's column.
public enum ChatItem: Sendable, Equatable, Identifiable {
    /// A day's name, centred ("Today").
    case day(String, at: Int64)
    case message(MessageItem)

    public var id: String {
        switch self {
        case .day(_, let at): "day-\(at)"
        case .message(let m): m.message.key
        }
    }
}

/// A message with where it stands in its run: a run (one sender, close
/// in time) reads as one block, its inner corners tight (docs/design.md,
/// Hearth Talk).
public struct MessageItem: Sendable, Equatable {
    public let message: ChatMessage
    /// The first of its run (the gap above is wider; its top corner round).
    public let startsRun: Bool
    /// The last of its run (its bottom corner round).
    public let endsRun: Bool
    /// The time in the bubble.
    public let time: String
}

@MainActor
@Observable
public final class ChatModel {
    public let roomId: Int64
    /// The chat (name, peer, online); nil until it is in the store.
    public private(set) var chat: Chat?
    public private(set) var items: [ChatItem] = []
    /// Who is typing now (from the live stream).
    public private(set) var typingNames: [String] = []
    /// The field's text. Typing tells the others (the core throttles).
    public var draft = "" {
        didSet {
            if !draft.isEmpty && draft != oldValue { talk.typing(roomId: roomId) }
        }
    }
    /// The message being answered (the quote over the field).
    public private(set) var replyingTo: ChatMessage?
    /// More messages before the first shown may be on Hearth.
    public private(set) var hasOlder = true
    /// The last action's error, in the core's words.
    public private(set) var error: String?

    /// How many messages are read from the store; grows by a page as the
    /// person scrolls up.
    @ObservationIgnored private var limit: UInt32 = ChatModel.page
    @ObservationIgnored private let talk: any TalkService
    @ObservationIgnored private let time: ChatTime
    @ObservationIgnored private let now: () -> Date

    /// A page of messages (plan: a chat's last 50 within 100 ms).
    public static let page: UInt32 = 50
    /// Messages of one sender further apart than this start a new run.
    static let runGapMs: Int64 = 5 * 60_000

    public init(talk: any TalkService, roomId: Int64, time: ChatTime = ChatTime(), now: @escaping () -> Date = Date.init) {
        self.talk = talk
        self.roomId = roomId
        self.time = time
        self.now = now
        reload()
    }

    /// The line under the name: who is typing, "online", or the group's
    /// size.
    public var status: String? {
        if let who = typingNames.first { return chat?.kind == .group ? "\(who) is typing…" : "typing…" }
        guard let chat else { return nil }
        switch chat.kind {
        case .direct: return chat.online ? "online" : nil
        case .group: return "\(chat.members) members"
        case .own: return nil
        }
    }

    /// Whether Send shows instead of the microphone.
    public var canSend: Bool {
        draft.contains { !$0.isWhitespace }
    }

    /// Reads the chat again from the store (synchronous).
    public func reload() {
        do {
            chat = try talk.room(id: roomId)
            if let typing = chat?.typing, typingNames.isEmpty { typingNames = typing }
            items = Self.items(try talk.messages(roomId: roomId, beforeSeq: nil, limit: limit), time: time, now: now())
        } catch {
            self.error = CoreErrors.message(error)
        }
    }

    /// The chat was opened: read up to its newest, then fetched from Hearth.
    public func opened() async {
        do {
            try await talk.markRead(roomId: roomId)
            try await talk.syncRoom(roomId: roomId)
        } catch {
            self.error = CoreErrors.message(error)
        }
        reload()
    }

    /// The top of the column came into view: one more page.
    public func loadOlder() async {
        guard hasOlder else { return }
        let shown = messageCount
        limit += Self.page
        reload()
        guard messageCount == shown else { return }
        // The store had no more: ask Hearth.
        do {
            hasOlder = try await talk.loadOlder(roomId: roomId)
        } catch {
            self.error = CoreErrors.message(error)
        }
        reload()
    }

    /// Someone in the chat is typing (the live stream).
    public func typing(_ names: [String]) {
        typingNames = names
    }

    // MARK: Writing

    /// Sends the draft (as a reply when one is being written). The bubble
    /// shows at once (optimistic); its ticks follow.
    public func send() {
        let text = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return }
        let reply = replyingTo?.key
        attempt {
            _ = try talk.sendText(roomId: roomId, text: text, replyTo: reply)
            draft = ""
            replyingTo = nil
        }
    }

    /// Sends a photo, a video or a file picked or taken.
    public func sendFile(path: String, mime: String, name: String, width: UInt32 = 0, height: UInt32 = 0, caption: String = "") {
        let reply = replyingTo?.key
        attempt {
            _ = try talk.sendFile(roomId: roomId, path: path, mime: mime, name: name, width: width, height: height,
                                  caption: caption, replyTo: reply)
            replyingTo = nil
        }
    }

    /// Sends a voice note recorded (AAC in audio/mp4).
    public func sendVoice(path: String, durationMs: Int64, waveform: [UInt8]) {
        attempt { _ = try talk.sendVoice(roomId: roomId, path: path, mime: "audio/mp4", durationMs: durationMs, waveform: waveform) }
    }

    /// A swipe on a bubble, or Reply in its menu.
    public func reply(to message: ChatMessage) {
        replyingTo = message
    }

    public func cancelReply() {
        replyingTo = nil
    }

    // MARK: A bubble's menu

    /// The reactions offered first in the long press's row.
    public static let quickReactions = ["❤️", "👍", "😂", "😮", "😢", "🙏"]

    /// Adds one's reaction, or takes it back.
    public func react(_ message: ChatMessage, _ emoji: String) {
        attempt { try talk.react(roomId: roomId, key: message.key, emoji: emoji) }
    }

    public func delete(_ message: ChatMessage, forEveryone: Bool) {
        attempt { try talk.delete(roomId: roomId, key: message.key, forEveryone: forEveryone) }
    }

    public func retry(_ message: ChatMessage) {
        attempt { try talk.retry(roomId: roomId, key: message.key) }
    }

    public func discard(_ message: ChatMessage) {
        attempt { try talk.discard(roomId: roomId, key: message.key) }
    }

    /// Sends a copy of the message to other chats.
    public func forward(_ message: ChatMessage, to rooms: [Int64]) async {
        do {
            try await talk.forward(roomId: roomId, key: message.key, to: rooms)
        } catch {
            self.error = CoreErrors.message(error)
        }
    }

    public func errorSeen() {
        error = nil
    }

    // MARK: Grouping

    /// The messages as the column draws them: a day's name before each
    /// day's first, each message with its place in its run.
    static func items(_ messages: [ChatMessage], time: ChatTime, now: Date) -> [ChatItem] {
        var out: [ChatItem] = []
        out.reserveCapacity(messages.count + 4)
        for (i, m) in messages.enumerated() {
            let prev = i > 0 ? messages[i - 1] : nil
            let next = i + 1 < messages.count ? messages[i + 1] : nil
            let newDay = prev.map { !time.sameDay($0.sentAtMs, m.sentAtMs) } ?? true
            if newDay { out.append(.day(time.dayLabel(m.sentAtMs, now: now), at: m.sentAtMs)) }
            out.append(.message(MessageItem(message: m, startsRun: newDay || !sameRun(prev, m, time),
                                            endsRun: !sameRun(m, next, time), time: time.time(m.sentAtMs))))
        }
        return out
    }

    /// Two neighbours belong to one run: one sender, one day, close in time,
    /// and neither a notice. The server writes as many (bots, the Copilot)
    /// under one sender id, so the name must match too.
    private static func sameRun(_ a: ChatMessage?, _ b: ChatMessage?, _ time: ChatTime) -> Bool {
        guard let a, let b else { return false }
        if case .notice = a.body { return false }
        if case .notice = b.body { return false }
        return a.senderId == b.senderId && a.senderName == b.senderName && time.sameDay(a.sentAtMs, b.sentAtMs) && b.sentAtMs - a.sentAtMs <= runGapMs
    }

    private var messageCount: Int {
        items.reduce(0) { if case .message = $1 { $0 + 1 } else { $0 } }
    }

    private func attempt(_ work: () throws -> Void) {
        do {
            try work()
            reload()
        } catch {
            self.error = CoreErrors.message(error)
        }
    }
}
