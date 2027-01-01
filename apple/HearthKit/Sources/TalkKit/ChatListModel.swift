// The chat list: the pinned chats' row of photos, the other chats as
// rows, search, and the rows' swipes (pin, mute, read).

import Foundation
import HearthKit
import Observation

/// One row of the list, ready to draw: what the row shows, worked out
/// once here so the view only lays it out.
public struct ChatRow: Sendable, Equatable, Identifiable {
    public let chat: Chat
    public var id: Int64 { chat.id }
    /// The time column ("09:41", "Yesterday", "Tuesday", "28/11").
    public let time: String
    /// The second line.
    public let line: RowLine
    /// The pinned row's label: the first word of the name ("Ada").
    public var shortName: String {
        String(chat.name.split(separator: " ").first ?? Substring(chat.name))
    }
}

/// A row's second line.
public enum RowLine: Sendable, Equatable {
    /// "typing…" (one person) or "Sam is typing…" in a group, in the accent.
    case typing(String)
    /// The last message: the group's sender first, the kind's icon (voice,
    /// sticker, file, photo), the text, and one's own ticks.
    case message(sender: String?, kind: MessageKind, text: String, ownStatus: MessageStatus?)
    /// No messages yet.
    case empty
}

@MainActor
@Observable
public final class ChatListModel {
    /// The pinned chats, Hearth's order.
    public private(set) var pinned: [ChatRow] = []
    /// The others, newest first; with a search, every match.
    public private(set) var rows: [ChatRow] = []
    /// What the search field holds; the list follows it.
    public var query = "" {
        didSet { if query != oldValue { reload() } }
    }
    /// The last action's error, in the core's words.
    public private(set) var error: String?

    /// Why a chat was not deleted, until it is read.
    public var notDeleted: String?

    @ObservationIgnored private let talk: any TalkService
    @ObservationIgnored private let time: ChatTime
    @ObservationIgnored private let now: () -> Date

    public init(talk: any TalkService, time: ChatTime = ChatTime(), now: @escaping () -> Date = Date.init) {
        self.talk = talk
        self.time = time
        self.now = now
        reload()
    }

    /// Reads the list again from the device's store (synchronous: the
    /// first frame draws from it).
    public func reload() {
        do {
            let searching = !query.trimmingCharacters(in: .whitespaces).isEmpty
            let chats = searching ? try talk.searchRooms(query: query) : try talk.rooms()
            let at = now()
            let made = chats.map { row($0, at) }
            pinned = searching ? [] : made.filter(\.chat.pinned)
            rows = searching ? made : made.filter { !$0.chat.pinned }
        } catch {
            self.error = CoreErrors.message(error)
        }
    }

    /// Fetches the list from Hearth (pull to refresh, the app's start).
    public func refresh() async {
        do {
            try await talk.syncRooms()
        } catch {
            self.error = CoreErrors.message(error)
        }
        reload()
    }

    // MARK: Swipes

    public func togglePinned(_ chat: Chat) async {
        await run { try await self.talk.setPinned(roomId: chat.id, on: !chat.pinned) }
    }

    /// Mute is Hearth's (the person's, on every device).
    public func toggleMuted(_ chat: Chat) async {
        await run { try await self.talk.setMuted(roomId: chat.id, on: !chat.muted) }
    }

    public func markRead(_ chat: Chat) async {
        await run { try await self.talk.markRead(roomId: chat.id) }
    }

    /// Leaves a group (touch and hold's Leave); the list loses it.
    public func leave(_ chat: Chat) async {
        await run { try await self.talk.leave(roomId: chat.id) }
    }

    /// Deletes a chat for the person, or for everyone in the group they
    /// own; Hearth's refusal (a call going on in it) is shown.
    public func delete(_ chat: Chat, forEveryone: Bool) async {
        do {
            try await talk.deleteChat(roomId: chat.id, forEveryone: forEveryone)
        } catch {
            notDeleted = CoreErrors.message(error)
        }
        reload()
    }

    /// The list's More menu: every chat read.
    public func markAllRead() async {
        let unread = (pinned + rows).filter { $0.chat.unread > 0 }.map(\.id)
        await run { for id in unread { try await self.talk.markRead(roomId: id) } }
    }

    public func errorSeen() {
        error = nil
    }

    // MARK: Internals

    private func row(_ chat: Chat, _ at: Date) -> ChatRow {
        ChatRow(chat: chat, time: chat.lastAtMs > 0 ? time.listLabel(chat.lastAtMs, now: at) : "", line: Self.line(chat))
    }

    /// The second line of a chat's row.
    static func line(_ chat: Chat) -> RowLine {
        if let who = chat.typing.first {
            return .typing(chat.kind == .group ? "\(who) is typing…" : "typing…")
        }
        guard let last = chat.last else { return .empty }
        let sender = chat.kind == .group && !last.own ? last.senderName : nil
        return .message(sender: sender, kind: last.kind, text: last.kind.words ?? last.text, ownStatus: last.own ? last.status : nil)
    }

    private func run(_ work: @escaping () async throws -> Void) async {
        do {
            try await work()
            reload()
        } catch {
            self.error = CoreErrors.message(error)
        }
    }
}
