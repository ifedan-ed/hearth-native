// The transfers view's model: uploads and downloads with their progress,
// conflicts to settle, and the changes Hearth refused.

import Foundation
import HearthCore
import Observation

@MainActor
@Observable
public final class TransfersModel {
    /// Unfinished transfers, and those finished in the last minute.
    public private(set) var items: [TransferInfo] = []
    /// Changes made offline that Hearth refused (or that still wait).
    public private(set) var pending: [PendingChange] = []
    /// Bytes done per transfer, from the core's progress (between the
    /// list's reads).
    public private(set) var done: [Int64: Int64] = [:]
    /// Each moving transfer's speed in bytes a second, from the core.
    public private(set) var speed: [Int64: Int64] = [:]
    public private(set) var error: String?
    @ObservationIgnored private let core: any HearthProtocol
    /// Finished and failed transfers the person cleared: no longer
    /// listed (the core lists a finished one for a minute after).
    @ObservationIgnored private var cleared: Set<Int64> = []

    /// Told when the person stopped a transfer: the platform ends the
    /// background tasks still sending it.
    @ObservationIgnored var stopped: @MainActor () -> Void = {}

    init(core: any HearthProtocol) {
        self.core = core
        reload()
    }

    /// Transfers not finished yet (the badge on the transfers button).
    public var active: Int { items.filter { $0.state == .queued || $0.state == .conflict || $0.state == .failed }.count }

    /// Something needs the person: a conflict, a failure or a refusal.
    public var needsAttention: Bool {
        items.contains { $0.state == .conflict || $0.state == .failed } || pending.contains(where: \.refused)
    }

    /// A transfer's share done, 0 to 1.
    public func fraction(_ t: TransferInfo) -> Double {
        guard t.size > 0 else { return t.state == .done ? 1 : 0 }
        return min(1, Double(max(done[t.id] ?? 0, t.done)) / Double(t.size))
    }

    /// Reads the transfers and queued changes again.
    public func reload() {
        do {
            items = try core.transfers().filter { $0.state != .cancelled && !cleared.contains($0.id) }
            pending = try core.pendingChanges()
            for t in items where t.state != .queued {
                done[t.id] = nil
                speed[t.id] = nil
            }
            // Waiting for a connection: nothing moves.
            for t in items where t.state == .queued && !t.error.isEmpty { speed[t.id] = nil }
        } catch {
            self.error = CoreErrors.message(error)
        }
    }

    func progress(id: Int64, done: Int64, size: Int64, perSecond: Int64) {
        self.done[id] = done
        speed[id] = perSecond
        // One that waited moves again: its row says so.
        if items.contains(where: { $0.id == id && $0.state == .queued && !$0.error.isEmpty }) { reload() }
    }

    /// A transfer under way in figures: bytes done of all, and the speed
    /// once there is one ("12.4 MB of 84 MB · 2.1 MB/s").
    public func figures(_ t: TransferInfo) -> String {
        let bytes = ByteCountFormatter.string(fromByteCount: min(t.size, max(done[t.id] ?? 0, t.done)), countStyle: .file)
        return "\(bytes) of \(ByteCountFormatter.string(fromByteCount: t.size, countStyle: .file))"
    }

    /// A moving transfer's speed ("2.1 MB/s"), shown small beside its
    /// bytes; nil until bytes move.
    public func speed(_ t: TransferInfo) -> String? {
        guard let rate = speed[t.id], rate > 0 else { return nil }
        return "\(ByteCountFormatter.string(fromByteCount: rate, countStyle: .file))/s"
    }

    public func resolve(_ t: TransferInfo, _ how: Resolution) {
        act { try self.core.resolveConflict(id: t.id, how: how) }
        if how == .discard { stopped() }
    }

    public func retry(_ t: TransferInfo) {
        act { try self.core.retryTransfer(id: t.id) }
    }

    public func cancel(_ t: TransferInfo) {
        act { try self.core.cancelTransfer(id: t.id) }
        stopped()
    }

    /// Whether a transfer is over (done, or failed and not to be tried
    /// again by itself): Clear and a swipe take it off the list.
    public static func isOver(_ t: TransferInfo) -> Bool {
        t.state == .done || t.state == .failed
    }

    /// The transfers Clear removes.
    public var finished: [TransferInfo] { items.filter(Self.isOver) }

    /// Takes a finished or failed transfer off the list; a failed one is
    /// given up (its staged copy removed, as Cancel does).
    public func clear(_ t: TransferInfo) {
        guard Self.isOver(t) else { return }
        cleared.insert(t.id)
        if t.state == .failed {
            cancel(t)
        } else {
            items.removeAll { $0.id == t.id }
        }
    }

    /// Clear: every finished and failed transfer off the list.
    public func clearFinished() {
        for t in finished { clear(t) }
    }

    /// Lets a refused change go; the folders it touched are listed again.
    public func drop(_ p: PendingChange) async {
        do {
            try await core.dropPending(n: p.n)
        } catch {
            self.error = CoreErrors.message(error)
        }
        reload()
    }

    /// The words of a transfer's state (a waiting one's say for what).
    public static func words(_ t: TransferInfo) -> String {
        switch t.state {
        case .queued: !t.error.isEmpty ? t.error : t.kind == .upload ? "Uploading" : "Downloading"
        case .done: "Done"
        case .failed: t.error.isEmpty ? "Failed" : t.error
        case .conflict: t.error == "exists" ? "A file of this name exists" : "Changed on Hearth"
        case .cancelled: "Cancelled"
        }
    }

    /// A queued change's words.
    public static func words(_ p: PendingChange) -> String {
        let name = p.path.split(separator: "/").last.map(String.init) ?? p.path
        let what = switch p.kind {
        case "mkdir": "New folder \(name)"
        case "move": "Move \(name)"
        case "delete": "Delete \(name)"
        default: "Favourite \(name)"
        }
        return p.refused ? "\(what): \(p.error)" : what
    }

    private func act(_ work: () throws -> Void) {
        do {
            try work()
        } catch {
            self.error = CoreErrors.message(error)
        }
        reload()
    }
}
