// A call: starting, answering or declining it through Talk, and its
// controls (mute, speaker, video, camera). The media itself is LiveKit's,
// behind CallMedia, which the app implements (LiveKit's SDK) and the
// tests fake; the system's call screen (CallKit) is the app's too.

import Foundation
import HearthCore
import HearthKit
import Observation

/// The call's sound and video: LiveKit's room in the app.
@MainActor
public protocol CallMedia: AnyObject {
    /// Joins LiveKit's room with the call's media key (frame encryption).
    func connect(_ join: CallTicket, microphone: Bool, camera: Bool) async throws
    /// Block a late connection from publishing devices while the call
    /// waits for Hearth to acknowledge the hang-up, before leave().
    func stopConnecting()
    func leave() async
    func setMicrophone(_ on: Bool) async
    func setCamera(_ on: Bool) async
    func setSpeaker(_ on: Bool)
    /// Front to back camera, or back.
    func switchCamera() async
    /// Puts the system's question to share this phone's screen; ``changed``
    /// tells once it is shared. A no is told by nobody.
    func shareScreen()
    /// At once: nothing of the screen is sent after it.
    func stopSharing()
    /// The media key turned (someone left).
    func setKey(_ key: [UInt8], index: UInt32)
    /// The bytes the call received so far (the others' media and the
    /// server's reports on what this device sends), nil while nothing is
    /// expected: ``StallWatch``.
    func receivedBytes() async -> UInt64?
    /// Whether this device may be used, or may still be asked for.
    func access(_ device: CallDevice) -> CallAccess
    /// Told when the other side's presence changes, or the room is lost.
    var changed: (@MainActor (CallMediaChange) -> Void)? { get set }
    /// Moves to another of the call's LiveKit rooms (a breakout room, or
    /// back to the main room): a new connection with the same key, the
    /// microphone and camera as they are.
    func move(url: String, token: String) async throws
    /// Sends a packet to the room on a data channel topic, or to one in it.
    func send(_ data: [UInt8], topic: String, to: String?) async
    /// Of those in the room but `asker`, this device came in first, so it
    /// hands over what the room shares (the web's call/board.ts, keeper).
    func isFirst(besides asker: String) -> Bool
    /// Told of each data packet from the room: its topic, its bytes, and
    /// who in the room sent it (nil: Hearth itself, or a host's hidden
    /// broadcast relay).
    var received: (@MainActor (_ topic: String, _ data: [UInt8], _ from: String?) -> Void)? { get set }
}

/// The data channel topics of a call (Hearth's call/breakouts.ts and
/// board.ts): the breakout plan changed, a host's broadcast, the board.
public enum CallTopic {
    public static let breakouts = "hearth.breakouts"
    public static let say = "hearth.say"
    public static let board = "hearth.board"
}

/// What a call needs the person's permission for.
public enum CallDevice: Sendable { case microphone, camera }

public enum CallAccess: Sendable {
    case allowed
    /// Not asked yet: the system's question can be put (while the app is
    /// in front).
    case unasked
    /// Refused: only the system's Settings change it.
    case refused
}

/// What a call goes on without, said on its screen with the way to mend
/// it. None of them ends the call.
public enum CallTrouble: Sendable, Equatable {
    /// The phone's sound would not start.
    case noSound
    case microphoneNotAllowed
    case cameraNotAllowed
    /// Taken by another app, or none here.
    case cameraUnavailable
    /// The person agreed, but the screen could not be shared.
    case screenNotShared
}

/// What LiveKit's room reports.
public enum CallMediaChange: Sendable, Equatable {
    /// Someone else is in the call (their video shown when `video`).
    case remote(present: Bool, video: Bool)
    /// The connection is gone and will not come back.
    case disconnected
    /// LiveKit is mending the connection (true) or mended it (false).
    case reconnecting(Bool)
    /// Everyone else, in LiveKit's order (a group call's grid).
    case people([CallPerson])
    /// The camera could not start (taken by another app, or none at all):
    /// the call goes on without it, shown off.
    case cameraFailed
    /// The microphone could not start: the call goes on, shown muted.
    case microphoneFailed
    /// The microphone could not be turned off: it is still heard.
    case muteFailed
    /// The camera could not be turned off: it is still seen.
    case cameraOffFailed
    /// The person has not allowed it: the same.
    case notAllowed(CallDevice)
    /// This phone's screen is shared, or no longer: by the person here or
    /// on the system's own control.
    case sharing(Bool)
    case sharingFailed
    /// The screens others in the room share, by LiveKit's track ids.
    case shares(Set<String>)
}

@MainActor
@Observable
public final class CallModel {
    public enum Phase: Sendable, Equatable {
        /// Asking Hearth and joining LiveKit.
        case connecting
        /// In the room, waiting for the other side.
        case calling
        /// Someone else is in the call since `since`.
        case active(since: Date)
        case ended
    }

    public let roomId: Int64
    /// Who the call is with (the chat's name).
    public let title: String
    public private(set) var phase: Phase = .connecting {
        didSet { if phase != oldValue { onPhase(phase) } }
    }
    /// Told of each new phase (TalkAppModel).
    @ObservationIgnored var onPhase: @MainActor (Phase) -> Void = { _ in }
    public private(set) var muted = false
    public private(set) var speaker: Bool
    public private(set) var camera: Bool
    /// This phone's screen is shared with the call.
    public private(set) var sharing = false
    /// In the call and not on hold: the screen may be shared.
    public var mayShare: Bool {
        switch phase {
        case .calling, .active: !onHold
        case .connecting, .ended: false
        }
    }
    /// The other side's video is on.
    public private(set) var remoteVideo = false
    public private(set) var error: String?
    /// The call never came about, for a reason another try may mend.
    public private(set) var failed = false
    public private(set) var trouble: CallTrouble?
    /// An ordinary phone call has the phone: nothing is heard or said.
    public private(set) var onHold = false
    static let couldNotConnect = "The call could not connect"
    static let notMuted = "Could not mute"
    static let cameraStillOn = "Could not turn the camera off"
    /// What Hearth or the phone did not do (End for everyone, a mute, the
    /// camera off), until ``problemSaid()``.
    public private(set) var problem: String?
    /// Hearth's id of the call, once started or joined.
    public private(set) var callId: Int64?
    /// The call this one was to get into, for another try.
    @ObservationIgnored private(set) var asked: Int64?
    /// An answer can hear the call is over before its ticket arrives.
    @ObservationIgnored private var answering: Int64?
    /// Said in place of the time: LiveKit mending the connection, or
    /// nothing received for a few seconds (``StallWatch``).
    public private(set) var reconnecting = false
    /// Everyone else, in the grid's order (``CallGrid/arrange(previous:people:size:)``).
    public private(set) var people: [CallPerson] = []
    /// The breakout room this device is in (0: the main room), and when
    /// the host's timer brings everyone back (Hearth's breakout rooms:
    /// the web splits a call, the apps follow).
    public private(set) var breakoutRoom: UInt32 = 0
    public private(set) var breakoutEnds: Date?
    /// The host's broadcasts heard in this call, newest last.
    public private(set) var said: [String] = []
    /// The whiteboard of the room this device is in.
    public let board: BoardModel
    /// Started here (not answered): the caller hears the ringback.
    public private(set) var outgoing = false
    /// The ring is over: answered, or unanswered for ``ringFor``.
    public private(set) var ringOver = false
    /// How long a call started here rings before it counts as unanswered
    /// (the web's RING_FOR, as an incoming call's ring here).
    @ObservationIgnored public var ringFor: Duration = .seconds(45)
    /// A direct chat's call ends by itself when nobody answers within
    /// ``ringFor``, as the web's; a group's stays open for whoever comes.
    @ObservationIgnored public var endsUnanswered = false
    /// A direct chat's call: hanging up ends it for both already, so End
    /// for everyone is never offered.
    @ObservationIgnored public var direct = false
    /// End for everyone is offered: this person hosts a group's call
    /// (Hearth's plan says so) and Hearth has not refused it.
    public private(set) var mayEndForEveryone = false
    /// Ended by this person's own press (hang up, End for everyone): the
    /// screen closes at once; otherwise it says why for a moment first.
    public private(set) var endedHere = false
    @ObservationIgnored private var endRefused = false
    @ObservationIgnored private var ringTimer: Task<Void, Never>?

    /// The caller's ringback tone plays: a call started here, connected,
    /// that nobody has joined yet and that has not rung out.
    public var ringing: Bool { outgoing && phase == .calling && !ringOver }

    @ObservationIgnored private let talk: any TalkService
    @ObservationIgnored private let media: any CallMedia
    @ObservationIgnored private let now: () -> Date
    @ObservationIgnored private var stall = StallWatch()
    @ObservationIgnored private var stalled = false
    @ObservationIgnored private var mending = false
    /// The others' shared screens already known: a track is new once, also
    /// after a reconnect.
    @ObservationIgnored private var knownShares: Set<String> = []
    @ObservationIgnored private var watching: Task<Void, Never>?
    @ObservationIgnored private var following: Task<Void, Never>?
    @ObservationIgnored private var timer: Task<Void, Never>?

    /// A call with `title`'s chat; `video` starts with the camera on (and
    /// the loudspeaker, as phones do for video).
    public init(talk: any TalkService, media: any CallMedia, roomId: Int64, title: String, video: Bool,
                now: @escaping () -> Date = Date.init) {
        self.talk = talk
        self.media = media
        self.roomId = roomId
        self.title = title
        self.now = now
        camera = video
        speaker = video
        board = BoardModel(
            send: { await media.send($0, topic: CallTopic.board, to: $1) }, keeps: { media.isFirst(besides: $0) },
            keep: { try await talk.saveBoard(roomId: roomId, board: $0, picture: $1, saved: $2) })
        media.changed = { [weak self] change in self?.mediaChanged(change) }
        media.received = { [weak self] topic, data, from in self?.received(topic, data, from: from) }
    }

    /// Starts a new call in the chat: it rings until someone joins.
    public func start() async {
        guard phase == .connecting, !outgoing, answering == nil else { return }
        outgoing = true
        await join { [talk, roomId, camera] in try await talk.startCall(roomId: roomId, video: camera) }
    }

    /// Answers a call someone started.
    public func answer(callId: Int64) async {
        guard phase == .connecting, !outgoing, answering == nil else { return }
        answering = callId
        asked = callId
        defer { answering = nil }
        await join { [talk, roomId] in try await talk.joinCall(roomId: roomId, callId: callId) }
    }

    /// Declines a call before joining it.
    public func decline(callId: Int64) async {
        try? await talk.declineCall(roomId: roomId, callId: callId)
        phase = .ended
    }

    public func hangUp() async {
        guard phase != .ended else { return }
        // Hearth is told first, its answer waited for (up to two seconds,
        // as the web's Hang up): a direct chat's call is over for both at
        // once, and the other side hears that before LiveKit's word that
        // this phone went (told but not waited for, LiveKit's word still
        // came first). The phase ends before: LiveKit's own report of the
        // room going, or Hearth's word of the call's end, is then not taken
        // for a lost connection, whose path forgot the call in the core so
        // the hang-up never reached Hearth (Maintainer's call of 2026-12-13).
        endedHere = true
        stopWatching()
        if let callId { await talk.hangUpCall(callId: callId) }
        await media.leave()
    }

    /// A host's End for everyone (Hearth's talk-call-end): the call is
    /// over for all in it, every breakout room too, and Hearth tells them.
    /// A refusal (403) takes the button away; a failure leaves the call on
    /// and is said.
    public func endForEveryone() async {
        guard let callId, phase != .ended else { return }
        let ended: Bool
        do {
            ended = try await talk.endCall(roomId: roomId, callId: callId)
        } catch {
            problem = CoreErrors.message(error)
            return
        }
        guard ended else {
            endRefused = true
            mayEndForEveryone = false
            return
        }
        guard phase != .ended else { return }
        endedHere = true
        stopWatching()
        await media.leave()
        talk.leftCall(callId: callId)
    }

    public func problemSaid() {
        problem = nil
    }

    /// The call ended for everyone (Hearth said so): out of it here, with
    /// nothing to tell Hearth.
    private func ended() async {
        guard phase != .ended else { return }
        stopWatching()
        await media.leave()
        if let callId { talk.leftCall(callId: callId) }
    }

    public func toggleMuted() async {
        guard phase != .ended else { return }
        muted.toggle()
        microphoneLost = false
        if !muted && trouble == .microphoneNotAllowed { trouble = nil }
        if callId != nil && !onHold { await media.setMicrophone(!muted) }
    }

    public func toggleCamera() async {
        guard phase != .ended else { return }
        camera.toggle()
        if trouble == .cameraNotAllowed || trouble == .cameraUnavailable { trouble = nil }
        if callId != nil { await media.setCamera(camera) }
    }

    /// Share screen, or Stop sharing.
    public func toggleSharing() {
        if sharing { return media.stopSharing() }
        guard mayShare else { return }
        if trouble == .screenNotShared { trouble = nil }
        media.shareScreen()
    }

    /// Held by the system for another call, or resumed: the microphone goes
    /// with it, and comes back as the person had it. A shared screen does
    /// not come back by itself: it would show the other call.
    func hold(_ on: Bool) async {
        guard phase != .ended, onHold != on else { return }
        onHold = on
        if on { media.stopSharing() }
        if callId != nil { await media.setMicrophone(!on && !muted) }
    }

    /// The call's sound would not start (``CallSound``), or did after all.
    func sound(missing: Bool) {
        guard phase != .ended else { return }
        if missing { trouble = .noSound } else if trouble == .noSound { trouble = nil }
    }

    /// The microphone again after it failed to start.
    func resumeMicrophone() async {
        guard trouble == .noSound else { return }
        trouble = nil
        if microphoneLost { await toggleMuted() }
    }
    /// Muted by a failure and not by the person.
    @ObservationIgnored private var microphoneLost = false

    /// The app came in front, or the person pressed the notice's button:
    /// what was not allowed is asked for now or, allowed meanwhile in
    /// Settings, turned on. False when only Settings can help.
    @discardableResult
    public func askAgain() async -> Bool {
        guard phase != .ended, let device = missing else { return true }
        guard media.access(device) != .refused else { return false }
        if device == .microphone { await toggleMuted() } else { await toggleCamera() }
        return true
    }

    private var missing: CallDevice? {
        switch trouble {
        case .microphoneNotAllowed: .microphone
        case .cameraNotAllowed: .camera
        default: nil
        }
    }

    public func toggleSpeaker() {
        guard phase != .ended else { return }
        speaker.toggle()
        if callId != nil { media.setSpeaker(speaker) }
    }

    public func switchCamera() async {
        guard phase != .ended, callId != nil else { return }
        await media.switchCamera()
    }

    /// Talk's call_key: the media key turned.
    public func keyChanged(callId: Int64, key: [UInt8], index: UInt32) {
        guard phase != .ended, callId == self.callId else { return }
        media.setKey(key, index: index)
    }

    /// Talk's call_changed: the call ended for everyone.
    public func callChanged(callId: Int64, active: Bool) async {
        guard callId == (self.callId ?? answering), !active else { return }
        await ended()
    }

    /// The time since the other side joined ("12:48"), or nil before.
    public func elapsed(at date: Date) -> String? {
        guard case .active(let since) = phase else { return nil }
        return Durations.clock(seconds: Int(date.timeIntervalSince(since)))
    }

    /// Every suspension can outlive the call. A late ticket still needs
    /// its matching leave, but must never turn on the microphone or camera.
    private func join(_ ask: @MainActor () async throws -> CallTicket) async {
        do {
            let join = try await ask()
            guard phase != .ended else {
                if endedHere { await talk.hangUpCall(callId: join.callId) }
                else { talk.leftCall(callId: join.callId) }
                return
            }
            callId = join.callId
            try await media.connect(join, microphone: !muted, camera: camera)
            guard phase != .ended else { return }
            media.setSpeaker(speaker)
            if phase == .connecting { phase = .calling }
            if outgoing && !ringOver { ringOut() }
            watching = Task { [weak self] in
                while !Task.isCancelled {
                    do {
                        guard let model = self else { return }
                        await model.checkMedia()
                    }
                    try? await Task.sleep(for: StallWatch.poll)
                }
            }
            await board.enter(anew: false)
            guard phase != .ended else { return }
            await refollow().value
        } catch {
            guard phase != .ended else { return }
            // Hearth's own words when it refused (the call is over); never
            // the text of an error from below, which says nothing to anyone.
            switch error as? CoreError {
            case .Refused, .Offline, .SignedOut, .Wiped, .UpdateRequired: self.error = CoreErrors.message(error)
            case .Internal, nil: self.error = Self.couldNotConnect
            }
            switch error as? CoreError {
            case .Internal, .Offline, nil: failed = true
            default: break
            }
            await ended()
        }
    }

    /// A packet from the room's data channel.
    private func received(_ topic: String, _ data: [UInt8], from: String?) {
        switch topic {
        case CallTopic.breakouts:
            refollow()
        case CallTopic.board:
            board.received(data, from: from)
        case CallTopic.say:
            // Only a host's relay (never someone in the room) broadcasts.
            if from == nil, let text = breakoutSaid(data: Data(data)) { said = Array((said + [text]).suffix(5)) }
        default:
            break
        }
    }

    /// Reads the plan and moves into the room Hearth places this person
    /// in (back to the main room once closed); a new room's board starts
    /// empty and is asked of the room. At the timer's end the plan is read
    /// again (Hearth closes the rooms then).
    public func followBreakouts() async {
        guard let callId, phase != .ended,
              let plan = try? await talk.breakouts(roomId: roomId, callId: callId), phase != .ended else { return }
        breakoutEnds = plan.open ? plan.endsAt : nil
        mayEndForEveryone = plan.host && !direct && !endRefused
        timer?.cancel()
        if let ends = breakoutEnds {
            let wait = max(0, ends.timeIntervalSince(now())) + 0.5
            timer = Task { [weak self] in
                try? await Task.sleep(for: .seconds(wait))
                if !Task.isCancelled { self?.refollow() }
            }
        }
        let target = plan.open ? plan.room : 0
        guard target != breakoutRoom,
              let ticket = try? await talk.breakoutJoin(roomId: roomId, callId: callId, room: target),
              phase != .ended else { return }
        do {
            try await media.move(url: ticket.url, token: ticket.token)
        } catch {
            return
        }
        guard phase != .ended else { return }
        breakoutRoom = target
        await board.enter(anew: true)
    }

    /// Follows the plan again after any reading under way, so two moves
    /// never overlap.
    @discardableResult private func refollow() -> Task<Void, Never> {
        let before = following
        let next = Task { [weak self] in
            await before?.value
            await self?.followBreakouts()
        }
        following = next
        return next
    }

    /// Takes a broadcast off the screen.
    public func dismissSaid() {
        said = []
    }

    private func mediaChanged(_ change: CallMediaChange) {
        guard phase != .ended else { return }
        switch change {
        case .remote(let present, let video):
            remoteVideo = present && video
            // Someone gone from a live call (their network dropped, they
            // are rejoining) leaves it live, its clock running, as on
            // Android: it went back to "Calling…" here, and the clock
            // started again from 0:00 when they came back.
            if present, phase == .calling || phase == .connecting {
                phase = .active(since: now())
                // Answered: the ring is over, even if they leave again.
                ringOver = true
                ringTimer?.cancel()
            }
        case .disconnected:
            // Lost, not hung up: the call may go on for the others or on
            // the person's other device, so Hearth is told nothing. Not
            // after a hang-up or the call's end (the room's own leaving).
            stopWatching()
            if let callId { talk.leftCall(callId: callId) }
            Task { [media] in await media.leave() }
        case .reconnecting(let on):
            mending = on
            say()
        case .people(let list):
            people = CallGrid.arrange(previous: people.map(\.id), people: list)
        case .cameraFailed:
            camera = false
            trouble = .cameraUnavailable
        case .microphoneFailed:
            muted = true
            microphoneLost = true
            trouble = .noSound
        case .muteFailed:
            muted = false
            problem = Self.notMuted
        case .cameraOffFailed:
            camera = true
            problem = Self.cameraStillOn
        case .notAllowed(.camera):
            camera = false
            // No microphone matters more, and is said first.
            if trouble != .microphoneNotAllowed { trouble = .cameraNotAllowed }
        case .notAllowed(.microphone):
            muted = true
            trouble = .microphoneNotAllowed
        case .sharing(let on):
            sharing = on
        case .sharingFailed:
            sharing = false
            // What the call itself goes without is said first.
            if trouble == nil { trouble = .screenNotShared }
        case .shares(let now):
            // The newest shows: a screen someone starts to share takes the
            // board's place here.
            if !now.isSubset(of: knownShares) { board.hide() }
            knownShares.formUnion(now)
        }
    }

    /// One sample of what the call received (``StallWatch``); the loop
    /// started at connecting calls it every ``StallWatch/poll``.
    public func checkMedia() async {
        guard phase != .ended else { return }
        let bytes = await media.receivedBytes()
        stalled = stall.sample(bytes, at: now())
        say()
    }

    private func say() {
        let on = phase != .ended && (mending || stalled)
        if reconnecting != on { reconnecting = on }
    }

    /// The ring's own end: after ``ringFor`` with nobody in, the tone
    /// stops, and a direct chat's call ends ("No answer").
    private func ringOut() {
        ringTimer?.cancel()
        ringTimer = Task { [weak self, ringFor] in
            try? await Task.sleep(for: ringFor)
            guard !Task.isCancelled, let self, self.phase == .calling, !self.ringOver else { return }
            self.ringOver = true
            if self.endsUnanswered {
                self.error = "No answer"
                await self.hangUp()
            }
        }
    }

    /// The call is over here: no more sampling, nothing said, no breakout
    /// timer.
    private func stopWatching() {
        media.stopConnecting()
        media.changed = nil
        media.received = nil
        // Before Hearth is told of a hang-up, which may take two seconds.
        media.stopSharing()
        sharing = false
        watching?.cancel()
        watching = nil
        following?.cancel()
        board.stop()
        timer?.cancel()
        ringTimer?.cancel()
        phase = .ended
        reconnecting = false
    }
}
