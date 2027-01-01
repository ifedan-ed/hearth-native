// One message's thread (the web's thread panel): its root and replies from
// the store at once, then from Hearth; replies sent optimistically like a
// chat's messages and shown in the thread alone. Opening it marks it read.

import Foundation
import HearthKit
import Observation

@MainActor
@Observable
public final class ThreadModel {
    public let roomId: Int64
    public let rootKey: String
    /// The root first, then the replies, grouped as a chat's column.
    public private(set) var items: [ChatItem] = []
    public var draft = ""
    public private(set) var error: String?
    /// Its own message was deleted, and the thread with it: it closes.
    public private(set) var gone = false

    @ObservationIgnored private let talk: any TalkService
    @ObservationIgnored private let time: ChatTime
    @ObservationIgnored private let now: () -> Date

    public init(talk: any TalkService, roomId: Int64, rootKey: String, time: ChatTime = ChatTime(), now: @escaping () -> Date = Date.init) {
        self.talk = talk
        self.roomId = roomId
        self.rootKey = rootKey
        self.time = time
        self.now = now
        reload()
    }

    public var canSend: Bool { draft.contains { !$0.isWhitespace } }

    /// Reads the thread again from the store.
    public func reload() {
        do {
            let group = try talk.room(id: roomId)?.kind == .group
            let messages = try talk.thread(roomId: roomId, rootKey: rootKey)
            items = ChatModel.items(messages, time: time, now: now(), group: group)
            gone = messages.isEmpty
        } catch {
            self.error = CoreErrors.message(error)
        }
    }

    /// The thread was opened: fetched from Hearth and marked read.
    public func opened() async {
        do {
            try await talk.syncThread(roomId: roomId, rootKey: rootKey)
            try await talk.markThreadRead(roomId: roomId, rootKey: rootKey)
        } catch {
            self.error = CoreErrors.message(error)
        }
        reload()
    }

    /// The person changed the field: the chat's others are told they are
    /// typing, as from the chat's own field.
    public func write(_ text: String) {
        guard text != draft else { return }
        draft = text
        if !text.isEmpty { talk.typing(roomId: roomId) }
    }

    public func send() {
        let text = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return }
        do {
            _ = try talk.sendThreadReply(roomId: roomId, rootKey: rootKey, text: text)
            draft = ""
        } catch {
            self.error = CoreErrors.message(error)
        }
        reload()
    }
}
