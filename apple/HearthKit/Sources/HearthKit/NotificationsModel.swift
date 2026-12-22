// Hearth's notifications in the app (the web's bell), kept by the core
// (hearth-core-bell): Hearth's list is the truth and the device follows
// it. Maintainer, 2026-12-10: a notification could not be deleted here, and
// ones deleted on the web still showed. Now each one is deleted by a
// swipe or all at once, read the same way, offline too (the core queues
// it); while the app is in front the core listens to Hearth, so what is
// read or deleted on the web or another device changes here within a
// moment, and at the next open otherwise. After every change the app
// icon's badge is the unread count, and what the phone still shows of a
// notification that is read or gone is taken off it (BellSystem). One
// the person takes off the phone is read here and on Hearth: iOS tells of
// one dismissed (``dismissed(_:)``), and a stack cleared at once is found
// by what the phone no longer shows (the core's bellLook).

import Foundation
import HearthCore
import Observation

/// The system's side of the bell: the app icon's badge and the
/// notifications the phone shows (UNUserNotificationCenter in the app).
public protocol BellSystem: Sendable {
    /// Sets the app icon's number.
    func setBadge(_ count: UInt32) async
    /// Hearth's notifications the phone shows now, each with Hearth's id
    /// (the push carried it) and when it was shown; nil when the phone
    /// cannot say (its notifications are off for the app).
    func shown() async -> [ShownNotification]?
    /// Takes the shown notifications with these ids off the phone.
    func withdraw(_ ids: [Int64]) async
}

/// No phone behind the bell: the models' tests, and an app model before
/// the app has set its own (``AppModel/bellSystem``).
public struct NoBellSystem: BellSystem {
    public init() {}
    public func setBadge(_ count: UInt32) async {}
    public func shown() async -> [ShownNotification]? { nil }
    public func withdraw(_ ids: [Int64]) async {}
}

/// The core's `BellObserver` as a stream read on the main actor: the core
/// calls it from any thread, and it only passes each call on (the same
/// shape as ``NotesEvents``).
final class BellEvents: BellObserver, @unchecked Sendable {
    let stream: AsyncStream<Void>
    private let continuation: AsyncStream<Void>.Continuation

    init() {
        // Only that something changed matters: a run of changes waiting
        // is one read.
        let (stream, continuation) = AsyncStream.makeStream(of: Void.self, bufferingPolicy: .bufferingNewest(1))
        self.stream = stream
        self.continuation = continuation
    }

    func bellChanged() {
        continuation.yield(())
    }
}

@MainActor
@Observable
public final class NotificationsModel {
    /// Newest first, as Hearth lists them.
    public private(set) var items: [AppNotification] = []
    /// How many are unread (the bell's mark and the icon's badge).
    public private(set) var unread: UInt32 = 0
    /// Hearth refused, in its words; nil otherwise (offline keeps the list).
    public private(set) var failure: String?

    @ObservationIgnored private let core: any HearthProtocol
    /// The phone's badge and shown notifications (the app sets it once).
    @ObservationIgnored public var system: any BellSystem
    /// Reads the core's changes (from the first line of init on).
    @ObservationIgnored private var listening: Task<Void, Never>?
    /// The core's run with Hearth while the app is in front.
    @ObservationIgnored private var running: Task<Void, Never>?
    /// The last follow of a change (``follow()`` runs them in order).
    @ObservationIgnored private var following: Task<Void, Never>?
    /// The app is in front (``resume()`` was called, ``pause()`` not since).
    @ObservationIgnored private var inFront = false

    /// `system` is the phone's badge and shown notifications.
    public init(core: any HearthProtocol, system: any BellSystem) {
        self.core = core
        self.system = system
        let events = BellEvents()
        core.bellObserve(observer: events)
        let stream = events.stream
        listening = Task { [weak self] in
            for await _ in stream {
                guard let self else { return }
                await self.follow()
            }
        }
        // The device's list at the first frame, with no network.
        read()
    }

    /// The app is in front: the core keeps the bell in step with Hearth
    /// (it reads the list at once, so this is also "at the next open")
    /// until ``pause()``. A second call while in front does nothing.
    public func resume() {
        guard !inFront else { return }
        inFront = true
        let ending = running
        running = Task { [weak self, core] in
            // A run that pause() ended is still on its way out: the core
            // runs one at a time, so the new one waits for it.
            await ending?.value
            guard self?.inFront == true else { return }
            // Ends at pause, or when the session is gone (the app then
            // signs out by the core's own word).
            try? await core.bellRun()
        }
    }

    /// The app went behind: the core stops listening. What is queued
    /// stays queued.
    public func pause() {
        inFront = false
        core.bellStop()
    }

    /// Signed out: nothing more is read.
    public func stop() {
        pause()
        listening?.cancel()
    }

    /// Sends what is waiting and reads Hearth's list now (the bell
    /// opened or pulled down; Hearth's silent push with the app behind).
    /// Offline, the device's list stays. Answers whether Hearth answered.
    @discardableResult
    public func refresh() async -> Bool {
        do {
            try await core.bellRefresh()
            failure = nil
            await follow()
            return true
        } catch CoreError.Offline {
            return false
        } catch {
            failure = CoreErrors.message(error)
            return false
        }
    }

    /// Marks one read (a swipe, or a tap that opens it).
    public func markRead(_ id: Int64) {
        change { try core.bellMarkRead(id: id) }
    }

    /// One the person dismissed on the phone, or tapped there: read here,
    /// and on Hearth before this returns, as the system lets the app run
    /// only so long (offline, it waits in the core).
    public func dismissed(_ id: Int64) async {
        markRead(id)
        await refresh()
    }

    /// The app went behind: what Hearth has not been told yet goes now,
    /// while the system still lets the app run.
    public func sendWaiting() async {
        guard let waiting = try? core.bellWaiting(), waiting > 0 else { return }
        await refresh()
    }

    /// Marks every one read.
    public func markAllRead() {
        change { try core.bellMarkRead(id: nil) }
    }

    /// Deletes one (a swipe): gone here at once, and on Hearth.
    public func delete(_ id: Int64) {
        change { try core.bellDelete(id: id) }
    }

    /// Deletes every one (Clear all).
    public func clearAll() {
        change { try core.bellClear() }
    }

    /// A change the person made: applied on the device by the core (it
    /// queues it for Hearth), shown in the same frame.
    private func change(_ apply: () throws -> Void) {
        do {
            try apply()
            failure = nil
        } catch {
            failure = CoreErrors.message(error)
        }
        read()
    }

    /// The list and the count from the device.
    private func read() {
        guard let page = try? core.bell() else { return }
        items = page.items
        unread = page.unread
    }

    /// After any change, here or on Hearth: the list, the icon's badge,
    /// and off the phone what it still shows of read or gone ones. One
    /// at a time, in order (a change heard while another is followed
    /// would otherwise ask the phone about the same notifications
    /// twice); returns when this one is done.
    private func follow() async {
        let before = following
        let mine = Task { [weak self] in
            await before?.value
            await self?.followOnce()
        }
        following = mine
        await mine.value
    }

    private func followOnce() async {
        read()
        // Looked at before the number is set: none unread, and iOS clears
        // what it shows by itself.
        let shown = await system.shown()
        let gone = (try? core.bellLook(shown: shown)) ?? []
        // The look may have found some cleared, so read.
        read()
        await system.setBadge(unread)
        if !gone.isEmpty { await system.withdraw(gone) }
    }
}
