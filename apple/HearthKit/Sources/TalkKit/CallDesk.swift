// The one call this device holds, between the system's call handling
// (CallKit, behind SystemCalls) and Talk (TalkAppModel): which call a
// ring, a push, a button or a system action is about, and what the system
// is told of it. No CallKit here, so the tests run its races on Linux
// over a stand-in that behaves as CallKit does.
//
// Two rules hold throughout:
//   - iOS wants a call reported for every VoIP push, or it ends the app
//     and stops its pushes. While a call is held the report names that
//     call, which CallKit refuses as one it has: nothing shows. Only with
//     no call held is a new one reported and ended at once.
//   - Everything is about one call by its own id. A word about an earlier
//     call never ends, answers or covers the one held now.

import Foundation

/// The system's call handling: CallKit in the app, a recorder in the tests.
@MainActor
public protocol SystemCalls: AnyObject {
    /// An incoming call to show. `refused` gets why when it is not shown
    /// (Do Not Disturb, a call with that id already there), else nil.
    /// `room`: the chat, by which the phone's Recents calls back.
    func incoming(_ id: UUID, room: Int64, name: String, video: Bool, refused: @escaping @MainActor (String?) -> Void)
    /// A call started here to put to the system, which then performs it
    /// (``CallDesk/performStart(_:)``). `refused` gets why it will not.
    func start(_ id: UUID, room: Int64, name: String, video: Bool, refused: @escaping @MainActor (String) -> Void)
    /// The person's End button: the system then performs it
    /// (``CallDesk/performEnd(_:)``).
    func end(_ id: UUID, refused: @escaping @MainActor (String) -> Void)
    /// Takes the call off hold (the system then performs it).
    func resume(_ id: UUID)
    func connecting(_ id: UUID)
    func connected(_ id: UUID)
    func ended(_ id: UUID, _ why: CallEnd)
}

/// Why a call the system knows is over.
public enum CallEnd: Sendable, Equatable {
    case remote, failed
    /// Answered or declined on another of the person's devices.
    case elsewhere
    /// Nobody answered: the phone's Recents has it as a missed call.
    case unanswered
}

@MainActor
public final class CallDesk {
    private struct Held {
        let id: UUID
        /// Hearth's call; nil for one started here.
        let callId: Int64?
        let roomId: Int64
        let title: String
        let video: Bool
        let incoming: Bool
        /// The system has the call under `id` (one started here only once
        /// it performs the start): a report may name it.
        var known: Bool
        var ringing: Bool
        /// The ring is over here, and the push that says so may still be
        /// coming (``quiet``): why it is over, as far as is known.
        var stopped: CallEnd?
        var connected = false
        weak var call: CallModel?
    }

    private let app: TalkAppModel
    /// nil in a test build's sample calls.
    private let system: (any SystemCalls)?
    private let sound: CallSound?
    private let media: @MainActor () -> any CallMedia
    private var held: Held?
    /// The push being handled was reported.
    private var covered = false
    private var handling = false
    private var quieting: Task<Void, Never>?
    /// The last calls that stopped or ended here: a ring for one of them,
    /// overtaken on its way by the call's end or by Decline, rings nothing.
    private var over: [Int64] = []

    /// How long a ring that Talk's live stream stopped stays with the
    /// system for the push saying the same, a moment behind it: ended at
    /// once, that push found no call to be reported against and showed an
    /// incoming call of its own.
    public var quiet: Duration = .seconds(1)
    /// A call rang here and nobody answered it, here or elsewhere.
    public var onMissed: @MainActor (_ roomId: Int64, _ name: String) -> Void = { _, _ in }

    public init(app: TalkAppModel, system: (any SystemCalls)?, sound: CallSound?, media: @escaping @MainActor () -> any CallMedia) {
        self.app = app
        self.system = system
        self.sound = sound
        self.media = media
        app.onIncoming = { [weak self] in self?.ring($0) }
        app.onRingEnded = { [weak self] in self?.ringEnded($0, $1) }
        app.onCallPhase = { [weak self] in self?.changed($0, $1) }
        sound?.onProblem = { [weak app] in app?.call?.sound(missing: $0) }
    }

    /// There is one call at a time. One already over (its screen says
    /// "Call ended" for a moment) or whose ring stopped is none.
    public var busy: Bool {
        if let held, held.stopped == nil { return true }
        return app.call.map { $0.phase != .ended } ?? false
    }

    // MARK: Pushes

    /// A VoIP push, read by the core (nil: not a call's).
    public func pushed(_ push: PushedCall?) {
        covered = false
        handling = true
        defer { handling = false }
        switch push?.state {
        case .ring:
            guard let push else { break }
            // Another call than the one whose ring just stopped.
            if let why = held?.stopped, held?.callId != push.callId { letGo(why) }
            if !busy, held?.callId != push.callId, !over.contains(push.callId) { app.pushed(push) }
        case .answered, .end:
            guard let push else { break }
            cover(push)
            finished(push.callId)
            app.pushed(push)
        case nil:
            break
        }
        if !covered { cover(push) }
    }

    /// Reports the push against the call held, which shows nothing, or
    /// with none held as a call that is over at once. The Phone app keeps
    /// that one in Recents too: it goes by its chat, as any call does, so
    /// it says who it was and calls back there.
    private func cover(_ push: PushedCall?) {
        guard let system else { return }
        covered = true
        if let held, held.known {
            system.incoming(held.id, room: held.roomId, name: held.title, video: held.video) { _ in }
            return
        }
        let id = UUID()
        // The chat's own name first: the push names who started the call,
        // which may be this person, on another device.
        let chat = push.map { app.callName(roomId: $0.roomId, caller: "") } ?? ""
        let name = chat.isEmpty ? push?.callerName ?? "" : chat
        system.incoming(id, room: name.isEmpty ? 0 : push?.roomId ?? 0, name: name.isEmpty ? "Hearth Talk" : name,
                        video: push?.video ?? false) { [weak system] _ in system?.ended(id, .elsewhere) }
    }

    // MARK: Ringing

    private func ring(_ invite: IncomingCall) {
        guard let system else { return }
        if let why = held?.stopped { letGo(why) }
        guard !busy, !over.contains(invite.callId) else { app.ringStopped(invite.callId); return }
        let id = UUID()
        let name = app.callName(roomId: invite.roomId, caller: invite.callerName)
        held = Held(id: id, callId: invite.callId, roomId: invite.roomId, title: name, video: invite.video,
                    incoming: true, known: true, ringing: true)
        covered = true
        system.incoming(id, room: invite.roomId, name: name, video: invite.video) { [weak self] refused in
            guard refused != nil, let self, self.held?.id == id else { return }
            self.held = nil
            self.app.ringStopped(invite.callId)
        }
    }

    private func ringEnded(_ callId: Int64, _ why: CallEnd) {
        guard let held, held.ringing, held.callId == callId else { return }
        if handling {
            letGo(why)
            return
        }
        guard held.stopped == nil else { return }
        self.held?.stopped = why
        quieting = Task { [weak self, quiet] in
            try? await Task.sleep(for: quiet)
            guard !Task.isCancelled, let self, self.held?.id == held.id else { return }
            self.letGo(why)
        }
    }

    // MARK: The person's buttons

    /// Starts a call in a chat, or with `joining` gets into that one,
    /// going on there already.
    public func start(roomId: Int64, title: String, video: Bool, joining: Int64? = nil) {
        if let why = held?.stopped { letGo(why) }
        guard !busy, app.incoming == nil else { return }
        let id = UUID()
        held = Held(id: id, callId: joining, roomId: roomId, title: title, video: video, incoming: false, known: false, ringing: false)
        guard let system else {
            _ = performStart(id)
            return
        }
        system.start(id, room: roomId, name: title, video: video) { [weak self] _ in
            if self?.held?.id == id { self?.held = nil }
        }
    }

    /// Tries a call that failed again: the same one while Hearth has it.
    public func retry(_ call: CallModel) {
        guard call.failed, app.call === call else { return }
        app.callClosed(call)
        start(roomId: call.roomId, title: call.title, video: call.camera, joining: call.callId ?? call.asked)
    }

    /// The call screen's End button.
    public func end() {
        let call = app.call
        guard let held, let system else {
            letGo(nil)
            Task { await call?.hangUp() }
            return
        }
        system.end(held.id) { [weak self] _ in
            // The system would not: the call ends all the same.
            guard let self, self.held?.id == held.id else { return }
            self.letGo(.remote)
            Task { await call?.hangUp() }
        }
    }

    // MARK: What the system asks

    /// The system starts the call (true: done, to be fulfilled at once).
    /// The joining goes on after: the system activates the call's sound
    /// only once the action is fulfilled, so nothing here waits for it.
    public func performStart(_ id: UUID) -> Bool {
        guard let held, held.id == id, !held.incoming, !held.known,
              let call = app.starting(roomId: held.roomId, title: held.title, video: held.video, media: media())
        else {
            if self.held?.id == id { self.held = nil }
            return false
        }
        self.held?.known = true
        self.held?.call = call
        system?.connecting(id)
        sound?.begin(speaker: held.video)
        Task {
            if let callId = held.callId { await call.answer(callId: callId) } else { await call.start() }
        }
        return true
    }

    /// The person answered (true: to be fulfilled at once, as above). The
    /// invitation is taken before anything else runs, so word that the
    /// call was answered, this answer's own, can never stop it.
    public func performAnswer(_ id: UUID) -> Bool {
        guard let held, held.id == id, held.ringing, held.stopped == nil, let callId = held.callId, app.incoming?.callId == callId,
              let call = app.answering(media: media())
        else { return false }
        self.held?.ringing = false
        self.held?.call = call
        sound?.begin(speaker: held.video)
        Task { await call.answer(callId: callId) }
        return true
    }

    /// The person ended or declined; false when it is not the call held.
    /// Returns once Hearth was told, which the system must wait for: the
    /// app may be suspended after.
    public func performEnd(_ id: UUID) async -> Bool {
        guard let held, held.id == id else { return false }
        letGo(nil)
        if held.ringing { await app.decline() } else { await held.call?.hangUp() }
        return true
    }

    /// The system's mute; false when the microphone is not so then, which
    /// its own screen must not show either.
    public func performMute(_ id: UUID, _ muted: Bool) async -> Bool {
        guard let held, held.id == id else { return false }
        guard let call = held.call else { return true }
        if call.muted != muted { await call.toggleMuted() }
        return call.muted == muted
    }

    /// An ordinary phone call took over (true), or gave the phone back.
    /// The sound stops and starts by the system's word on the session.
    public func performHold(_ id: UUID, _ on: Bool) async -> Bool {
        guard let held, held.id == id, let call = held.call else { return false }
        await call.hold(on)
        return true
    }

    /// The call screen's Resume.
    public func resume() {
        if let held { system?.resume(held.id) }
    }

    /// The system dropped every call.
    public func reset() {
        let was = held
        letGo(nil)
        if let was, was.ringing, let callId = was.callId { app.ringStopped(callId) }
        Task { await was?.call?.hangUp() }
    }

    // MARK: The call's own course

    private func changed(_ call: CallModel, _ phase: CallModel.Phase) {
        guard let held, held.call === call else { return }
        switch phase {
        case .calling:
            sound?.joined()
        case .active:
            sound?.joined()
            // Told once, when the other side joins: told at the start, the
            // phone showed a call nobody had answered as answered. A call
            // answered here is connected by its answer.
            guard !held.incoming, !held.connected else { return }
            self.held?.connected = true
            system?.connected(held.id)
        case .ended:
            // From the model and not the call screen, which draws nothing
            // while the phone is locked: the call stayed held, and the
            // next one was refused.
            letGo(call.error == nil ? .remote : .failed)
        case .connecting:
            break
        }
    }

    /// The call is no longer held; the system is told `why` unless it
    /// knows (it ended the call itself).
    private func letGo(_ why: CallEnd?) {
        quieting?.cancel()
        quieting = nil
        guard let held else { return }
        self.held = nil
        if held.call != nil { sound?.end() }
        if let id = held.incoming ? held.callId : held.call?.callId { finished(id) }
        if let why { system?.ended(held.id, why) }
        if why == .unanswered { onMissed(held.roomId, held.title) }
    }

    private func finished(_ callId: Int64) {
        guard !over.contains(callId) else { return }
        over = Array((over + [callId]).suffix(8))
    }

    /// No sound, or a microphone that would not start: both tried again.
    public func retrySound() {
        sound?.retry()
        Task { await app.call?.resumeMicrophone() }
    }
}
