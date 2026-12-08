// Send later (the web's later-ui.tsx): a few times worked out in the
// device's time zone for Send's menu, and a chat's scheduled messages
// (change, send at once, delete). The core seals the words when they are
// written; Hearth sends them at the time.

import Foundation
import HearthKit
import Observation

/// One of Send's menu times.
public enum LaterPreset: Equatable, Sendable {
    /// Today at 18:00 (offered before 17:00).
    case today(Date)
    /// Tomorrow at 9:00.
    case tomorrow(Date)
    /// Next Monday at 9:00 (unless that is tomorrow).
    case monday(Date)

    public var date: Date {
        switch self {
        case .today(let d), .tomorrow(let d), .monday(let d): d
        }
    }

    /// The menu's times from `now`, as the web's presets.
    public static func presets(now: Date, calendar: Calendar = .current) -> [LaterPreset] {
        let today = calendar.startOfDay(for: now)
        func at(_ days: Int, _ hour: Int) -> Date {
            let day = calendar.date(byAdding: .day, value: days, to: today)!
            return calendar.date(bySettingHour: hour, minute: 0, second: 0, of: day)!
        }
        var out: [LaterPreset] = []
        if calendar.component(.hour, from: now) < 17 { out.append(.today(at(0, 18))) }
        out.append(.tomorrow(at(1, 9)))
        // Weekday: 1 is Sunday, 2 Monday.
        let toMonday = (2 - calendar.component(.weekday, from: today) + 7) % 7
        let days = toMonday == 0 ? 7 : toMonday
        if days != 1 { out.append(.monday(at(days, 9))) }
        return out
    }
}

/// Which of Send later's sheets is open over the chat.
public enum LaterSheet: String, Identifiable, Sendable {
    /// A day and a time of one's own.
    case custom
    /// The chat's scheduled messages.
    case list
    public var id: String { rawValue }
}

/// A chat's scheduled messages, from Hearth (opened by the core).
@MainActor
@Observable
public final class LaterModel {
    public let roomId: Int64
    /// Nil while loading.
    public private(set) var items: [LaterMessage]?
    public private(set) var error: String?
    @ObservationIgnored private let talk: any TalkService

    public init(talk: any TalkService, roomId: Int64) {
        self.talk = talk
        self.roomId = roomId
    }

    public func load() async {
        await run { self.items = try await self.talk.scheduled(roomId: self.roomId) }
    }

    public func sendNow(_ id: Int64) async {
        await run { try await self.talk.sendLaterNow(roomId: self.roomId, id: id) }
    }

    public func delete(_ id: Int64) async {
        await run { try await self.talk.deleteLater(roomId: self.roomId, id: id) }
    }

    /// New words (nil: unchanged), a new time (nil: unchanged), or both.
    public func edit(_ id: Int64, text: String?, at: Date?) async {
        await run {
            try await self.talk.editLater(roomId: self.roomId, id: id, text: text, atMs: at.map { Int64($0.timeIntervalSince1970 * 1000) })
        }
    }

    /// Does the work, then reads the list again; a refusal is said.
    private func run(_ work: @escaping () async throws -> Void) async {
        do {
            try await work()
            items = try await talk.scheduled(roomId: roomId)
            error = nil
        } catch {
            self.error = CoreErrors.message(error)
            if items == nil { items = [] }
        }
    }
}
