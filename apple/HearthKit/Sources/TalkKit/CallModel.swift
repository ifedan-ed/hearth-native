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
    func leave() async
    func setMicrophone(_ on: Bool) async
    func setCamera(_ on: Bool) async
    func setSpeaker(_ on: Bool)
    /// Front to back camera, or back.
    func switchCamera() async
    /// The media key turned (someone left).
    func setKey(_ key: [UInt8], index: UInt32)
    /// Told when the other side's presence changes, or the room is lost.
    var changed: (@MainActor (CallMediaChange) -> Void)? { get set }
    /// Moves to another of the call's LiveKit rooms (a breakout room, or
    /// back to the main room): a new connection with the same key, the
    /// microphone and camera as they are.
    func move(url: String, token: String) async throws
    /// Sends a packet to the room on a data channel topic.
    func send(_ data: [UInt8], topic: String) async
    /// Told of each data packet from the room: its topic, its bytes, and
    /// whether someone in the room sent it (false: Hearth itself, or a
    /// host's hidden broadcast relay).
    var received: (@MainActor (_ topic: String, _ data: [UInt8], _ fromSomeone: Bool) -> Void)? { get set }
}

/// The data channel topics of a call (Hearth's call/breakouts.ts and
/// board.ts): the breakout plan changed, a host's broadcast, the board.
public enum CallTopic {
    public static let breakouts = "hearth.breakouts"
    public static let say = "hearth.say"
    public static let board = "hearth.board"
}

/// What LiveKit's room reports.
public enum CallMediaChange: Sendable, Equatable {
    /// Someone else is in the call (their video shown when `video`).
    case remote(present: Bool, video: Bool)
    /// The connection is gone and will not come back.
    case disconnected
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
    /// The breakout room this device is in (0: the main room), and when
    /// the host's timer brings everyone back (Hearth's breakout rooms:
    /// the web splits a call, the apps follow).
    public private(set) var breakoutRoom: UInt32 = 0
    public private(set) var breakoutEnds: Date?
    /// The host's broadcasts heard in this call, newest last.
    public private(set) var said: [String] = []
    /// The whiteboard of the room this device is in (nil while nobody has
    /// opened or drawn on it).
    public private(set) var board: BoardScene?

    @ObservationIgnored private let talk: any TalkService
    @ObservationIgnored private let media: any CallMedia
    @ObservationIgnored private let now: () -> Date
    /// The room's board as its packets come (the core settles it).
    @ObservationIgnored private var boardModel = CallBoard()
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
        media.changed = { [weak self] change in self?.mediaChanged(change) }
        media.received = { [weak self] topic, data, fromSomeone in self?.received(topic, data, fromSomeone: fromSomeone) }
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
        phase = .ended
        timer?.cancel()
        await media.leave()
        if let callId { talk.leftCall(callId: callId) }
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
            await media.send([UInt8](boardAsk()), topic: CallTopic.board)
            await refollow().value
        } catch {
            self.error = CoreErrors.message(error)
            phase = .ended
        }
    }

    /// A packet from the room's data channel.
    private func received(_ topic: String, _ data: [UInt8], fromSomeone: Bool) {
        switch topic {
        case CallTopic.breakouts:
            refollow()
        case CallTopic.board:
            if boardModel.take(data: Data(data)) { board = boardModel.scene() }
        case CallTopic.say:
            // Only a host's relay (never someone in the room) broadcasts.
            if !fromSomeone, let text = breakoutSaid(data: Data(data)) { said = Array((said + [text]).suffix(5)) }
        default:
            break
        }
    }

    /// Reads the plan and moves into the room Hearth places this person
    /// in (back to the main room once closed); a new room's board starts
    /// empty and is asked of the room. At the timer's end the plan is read
    /// again (Hearth closes the rooms then).
    public func followBreakouts() async {
        guard let callId, phase != .ended, let plan = try? await talk.breakouts(roomId: roomId, callId: callId) else { return }
        breakoutEnds = plan.open ? plan.endsAt : nil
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
              let ticket = try? await talk.breakoutJoin(roomId: roomId, callId: callId, room: target) else { return }
        do {
            try await media.move(url: ticket.url, token: ticket.token)
        } catch {
            return
        }
        breakoutRoom = target
        boardModel = CallBoard()
        board = nil
        await media.send([UInt8](boardAsk()), topic: CallTopic.board)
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
        switch change {
        case .remote(let present, let video):
            remoteVideo = present && video
            if present, case .active = phase { return }
            if present { phase = .active(since: now()) } else if case .active = phase { phase = .calling }
        case .disconnected:
            phase = .ended
        }
    }
}
