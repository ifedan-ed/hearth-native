// The rules of a call's screen that need no LiveKit, shared with Android's
// call/CallRules.kt and the web's call/stage.ts and call/stall.ts: who is
// on a group call's first page, and when the call says Reconnecting.

import Foundation

/// Someone else in a call, as the call screen draws them.
public struct CallPerson: Sendable, Equatable, Identifiable {
    /// LiveKit's identity.
    public let id: String
    public let name: String
    /// Their camera comes.
    public let video: Bool
    public let speaking: Bool
    public let lastSpokeAt: Date?

    public init(id: String, name: String, video: Bool, speaking: Bool = false, lastSpokeAt: Date? = nil) {
        self.id = id
        self.name = name
        self.video = video
        self.speaking = speaking
        self.lastSpokeAt = lastSpokeAt
    }
}

/// A group call's grid: pages of ``page`` people. Everyone keeps their
/// place from one change to the next; whoever speaks (or spoke last) is
/// brought onto the first page in the place of the one there who spoke
/// longest ago, so the speaker is always in view and nobody else moves.
public enum CallGrid {
    /// People a page: two by two on a phone.
    public static let page = 4

    /// `people` in the order to draw them, `previous` being the ids in
    /// their last order (newcomers go at the end).
    public static func arrange(previous: [String], people: [CallPerson], size: Int = page) -> [CallPerson] {
        let byId = Dictionary(people.map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
        let seen = Set(previous)
        var order = previous.compactMap { byId[$0] } + people.filter { !seen.contains($0.id) }
        guard let main = speaker(people), let at = order.firstIndex(where: { $0.id == main.id }), at >= size else { return order }
        var out: Int?
        for i in 0..<min(size, order.count) where !order[i].speaking {
            let spoke = order[i].lastSpokeAt ?? .distantPast
            if out == nil || spoke < (order[out!].lastSpokeAt ?? .distantPast) { out = i }
        }
        guard let out else { return order }
        order.swapAt(out, at)
        return order
    }

    /// Who the call is about now: the first one speaking, else the one who
    /// spoke last, else nobody.
    public static func speaker(_ people: [CallPerson]) -> CallPerson? {
        people.first(where: \.speaking) ?? people.filter { $0.lastSpokeAt != nil }.max { $0.lastSpokeAt! < $1.lastSpokeAt! }
    }

    /// The pages of an arranged list.
    public static func pages(_ order: [CallPerson], size: Int = page) -> [[CallPerson]] {
        stride(from: 0, to: order.count, by: size).map { Array(order[$0..<min($0 + size, order.count)]) }
    }
}

/// Whether a call's media stopped arriving, said as Reconnecting: LiveKit's
/// own word comes from its signalling, which a cut stops too, so a short
/// cut showed a frozen picture and no word. The call samples the bytes it
/// received every ``poll``; when they stand still for ``stall`` while
/// something was expected, the call is stalled until they move again.
public struct StallWatch: Sendable {
    public static let stall: TimeInterval = 2.5
    public static let poll: Duration = .milliseconds(500)

    private var bytes: UInt64?
    private var since = Date.distantPast

    public init() {}

    /// The bytes received so far at `now`, nil while nothing is expected
    /// (alone, everyone silent with no camera); true while the media
    /// stands still.
    public mutating func sample(_ bytes: UInt64?, at now: Date) -> Bool {
        guard let bytes else {
            self.bytes = nil
            return false
        }
        // Any change is media arriving: more, or fewer when a track left
        // the count.
        if bytes != self.bytes {
            self.bytes = bytes
            since = now
            return false
        }
        return now.timeIntervalSince(since) >= Self.stall
    }
}
