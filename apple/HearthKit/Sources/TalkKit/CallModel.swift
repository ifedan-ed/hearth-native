// A call: starting, answering or declining it through Talk, and its
// controls (mute, speaker, video, camera). The media itself is LiveKit's,
// behind CallMedia, which the app implements (LiveKit's SDK) and the
// tests fake; the system's call screen (CallKit) is the app's too.

import Foundation
import HearthKit
import Observation

/// The call's sound and video: LiveKit's room in the app.
@MainActor
public protocol CallMedia: AnyObject {
    /// Joins LiveKit's room with the call's media key (frame encryption).
    func connect(_ join: CallTicket, microphone: Bool, camera: Bool) async throws
    func leave() async
    func setMicrophone(_ on: Bool) async
    func setCamera(_ on: Bool) async
    func setSpeaker(_ on: Bool)
    /// Front to back camera, or back.
    func switchCamera() async
    /// The media key turned (someone left).
    func setKey(_ key: [UInt8], index: UInt32)
    /// The bytes the call received so far (the others' media and the
    /// server's reports on what this device sends), nil while nothing is
    /// expected: ``StallWatch``.
    func receivedBytes() async -> UInt64?
    /// Told when the other side's presence changes, or the room is lost.
    var changed: (@MainActor (CallMediaChange) -> Void)? { get set }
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
    public private(set) var phase: Phase = .connecting
    public private(set) var muted = false
    public private(set) var speaker: Bool
    public private(set) var camera: Bool
    /// The other side's video is on.
    public private(set) var remoteVideo = false
    public private(set) var error: String?
    /// Hearth's id of the call, once started or joined.
    public private(set) var callId: Int64?
    /// Said in place of the time: LiveKit mending the connection, or
    /// nothing received for a few seconds (``StallWatch``).
    public private(set) var reconnecting = false
    /// Everyone else, in the grid's order (``CallGrid/arrange(previous:people:size:)``).
    public private(set) var people: [CallPerson] = []

    @ObservationIgnored private let talk: any TalkService
    @ObservationIgnored private let media: any CallMedia
    @ObservationIgnored private let now: () -> Date
    @ObservationIgnored private var stall = StallWatch()
    @ObservationIgnored private var stalled = false
    @ObservationIgnored private var mending = false
    @ObservationIgnored private var watching: Task<Void, Never>?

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
        media.changed = { [weak self] change in self?.mediaChanged(change) }
    }

    /// Starts a new call in the chat.
    public func start() async {
        await join { [talk, roomId, camera] in try await talk.startCall(roomId: roomId, video: camera) }
    }

    /// Answers a call someone started.
    public func answer(callId: Int64) async {
        await join { [talk, roomId] in try await talk.joinCall(roomId: roomId, callId: callId) }
    }

    /// Declines a call before joining it.
    public func decline(callId: Int64) async {
        try? await talk.declineCall(roomId: roomId, callId: callId)
        phase = .ended
    }

    public func hangUp() async {
        guard phase != .ended else { return }
        stopWatching()
        await media.leave()
        // Hearth is told: a direct chat's call is over for both at once,
        // not when LiveKit notices this device gone (the other side then
        // waited for it to come back).
        if let callId { talk.hangUpCall(callId: callId) }
    }

    public func toggleMuted() async {
        muted.toggle()
        await media.setMicrophone(!muted)
    }

    public func toggleCamera() async {
        camera.toggle()
        await media.setCamera(camera)
    }

    public func toggleSpeaker() {
        speaker.toggle()
        media.setSpeaker(speaker)
    }

    public func switchCamera() async {
        await media.switchCamera()
    }

    /// Talk's call_key: the media key turned.
    public func keyChanged(callId: Int64, key: [UInt8], index: UInt32) {
        guard callId == self.callId else { return }
        media.setKey(key, index: index)
    }

    /// Talk's call_changed: the call ended for everyone.
    public func callChanged(callId: Int64, active: Bool) async {
        guard callId == self.callId, !active else { return }
        await hangUp()
    }

    /// The time since the other side joined ("12:48"), or nil before.
    public func elapsed(at date: Date) -> String? {
        guard case .active(let since) = phase else { return nil }
        return Durations.clock(seconds: Int(date.timeIntervalSince(since)))
    }

    private func join(_ ask: @escaping () async throws -> CallTicket) async {
        phase = .connecting
        do {
            let join = try await ask()
            callId = join.callId
            try await media.connect(join, microphone: !muted, camera: camera)
            media.setSpeaker(speaker)
            if phase == .connecting { phase = .calling }
            watching = Task { [weak self] in
                while !Task.isCancelled {
                    do {
                        guard let model = self else { return }
                        await model.checkMedia()
                    }
                    try? await Task.sleep(for: StallWatch.poll)
                }
            }
        } catch {
            self.error = CoreErrors.message(error)
            phase = .ended
        }
    }

    private func mediaChanged(_ change: CallMediaChange) {
        switch change {
        case .remote(let present, let video):
            remoteVideo = present && video
            if present, case .active = phase { return }
            if present { phase = .active(since: now()) } else if case .active = phase { phase = .calling }
        case .disconnected:
            // Lost, not hung up: the call may go on for the others or on
            // the person's other device, so Hearth is told nothing.
            stopWatching()
            if let callId { talk.leftCall(callId: callId) }
        case .reconnecting(let on):
            mending = on
            say()
        case .people(let list):
            people = CallGrid.arrange(previous: people.map(\.id), people: list)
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

    /// The call is over here: no more sampling, nothing said.
    private func stopWatching() {
        watching?.cancel()
        watching = nil
        phase = .ended
        reconnecting = false
    }
}
