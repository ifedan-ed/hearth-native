// A meeting by its link (Hearth's talk-meeting-*; docs/manual/user/talk.md,
// "Joining a meeting"), as the web's page does it: the meeting read, a name
// typed when the visitor is not signed in, Join with video or audio only,
// and the lobby: asking for the call is the knock, asked again every few
// seconds until someone lets the visitor in or turns them away. In the
// call, those who may let others in see who waits; the chat goes over the
// call's data channel (MeetingMedia).

import Foundation
import HearthCore
import HearthKit
import Observation

/// One line of a meeting's chat.
public struct MeetChatLine: Sendable, Equatable, Identifiable {
    public let id: String
    /// The writer as the call knows them, and their name.
    public let from: String
    public let name: String
    public let text: String
    public let atMs: Int64
    public let mine: Bool

    public init(id: String, from: String, name: String, text: String, atMs: Int64, mine: Bool) {
        self.id = id
        self.from = from
        self.name = name
        self.text = text
        self.atMs = atMs
        self.mine = mine
    }
}

/// A meeting's call as the model uses it: LiveKit's room with no
/// end-to-end key, and the chat over its data channel (the app's
/// LiveKitMeeting; tests give a stand-in).
@MainActor
public protocol MeetingMedia: AnyObject {
    func connect(url: String, token: String, video: Bool) async throws
    /// The microphone on or off; whether it is on then.
    func setMicrophone(_ on: Bool) async -> Bool
    /// The camera on or off; whether it is on then.
    func setCamera(_ on: Bool) async -> Bool
    func leave() async
    /// Told when the call was closed from the other side, or its
    /// connection was given up: never after `leave`.
    var lost: (@MainActor () async -> Void)? { get set }
    /// The chat so far, oldest first.
    var chat: [MeetChatLine] { get }
    /// Lines not seen while the chat was closed.
    var unread: Int { get }
    /// Says something to everyone in the call; false when it could not go.
    func say(_ text: String) async -> Bool
    /// The chat is open (its lines read) or closed.
    func chatSeen(_ open: Bool)
}

/// Where the visitor is in a meeting.
public enum MeetingStage: Sendable, Equatable {
    case loading
    /// Ended, or not there (with Hearth's words).
    case gone(String)
    /// A visitor not signed in types a name first.
    case name
    case ready
    /// Knocked: waiting in the lobby.
    case waiting
    case turnedAway
    /// Held on another service: its page on the web is shown instead.
    case elsewhere(URL)
    case inCall(callId: Int64)
    /// Hung up: the screen closes.
    case left
}

@MainActor
@Observable
public final class MeetingModel {
    public private(set) var stage: MeetingStage = .loading
    public private(set) var info: MeetingInfo?
    public var name = ""
    public private(set) var video = true
    public private(set) var microphone = true
    public private(set) var camera = true
    public private(set) var error: String?
    /// Hearth refused this person's End for everyone (403): not offered again.
    public private(set) var endRefused = false
    /// The call closed without a hang-up here; the meeting may be joined again.
    public private(set) var callOver = false

    @ObservationIgnored private let meeting: any TalkMeetingProtocol
    @ObservationIgnored public let media: any MeetingMedia
    @ObservationIgnored private let every: Duration
    @ObservationIgnored private var polling: Task<Void, Never>?

    public init(meeting: any TalkMeetingProtocol, media: any MeetingMedia, every: Duration = .seconds(3)) {
        self.meeting = meeting
        self.media = media
        self.every = every
        media.lost = { [weak self] in await self?.callLost() }
    }

    /// The call closed from the other side: the meeting is over, or it is
    /// offered again as before joining.
    private func callLost() async {
        guard case .inCall = stage else { return }
        polling?.cancel()
        let now = try? await meeting.info()
        guard case .inCall = stage else { return }
        if let now { info = now }
        callOver = true
        stage = now.map(Self.stage(of:)) ?? .ready
    }

    /// Reads the meeting (the screen appeared).
    public func load() async {
        do {
            let info = try await meeting.info()
            self.info = info
            stage = Self.stage(of: info)
        } catch {
            stage = .gone(CoreErrors.message(error))
        }
    }

    private static func stage(of info: MeetingInfo) -> MeetingStage {
        if let page = info.webPage.flatMap(URL.init(string:)) { return .elsewhere(page) }
        if info.ended { return .gone("This meeting has ended") }
        if info.lobby == "refused" { return .turnedAway }
        return info.me.isEmpty ? .name : .ready
    }

    /// A guest's name typed: comes in under it.
    public func continueAsGuest() async {
        let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty else { return }
        do {
            let info = try await meeting.joinAsGuest(name: name)
            self.info = info
            stage = Self.stage(of: info)
            error = nil
        } catch {
            self.error = CoreErrors.message(error)
        }
    }

    /// Join with video or audio only: the call, or the lobby.
    public func join(video: Bool) async {
        self.video = video
        camera = video
        microphone = true
        error = nil
        callOver = false
        await knock()
    }

    private func knock() async {
        let answer: MeetingCallState
        do {
            answer = try await meeting.call(video: video)
        } catch {
            self.error = CoreErrors.message(error)
            stage = .ready
            return
        }
        switch answer {
        case .joined(let callId, let url, let token): await enter(callId: callId, url: url, token: token)
        case .waiting:
            stage = .waiting
            poll { await $0.knock() }
        case .turnedAway: stage = .turnedAway
        }
    }

    private func enter(callId: Int64, url: String, token: String) async {
        polling?.cancel()
        stage = .inCall(callId: callId)
        do {
            try await media.connect(url: url, token: token, video: video)
            // Coming in turns both on: what was turned off meanwhile goes
            // off again, so that none is heard or seen while shown off.
            if !microphone { microphone = await media.setMicrophone(false) }
            if video && !camera { camera = await media.setCamera(false) }
        } catch {
            self.error = CoreErrors.message(error)
        }
        // Those who let others in see who waits, read again every few seconds.
        if info?.admits == true { poll { await $0.refresh() } }
    }

    /// Asks again after a while, once (each answer decides the next).
    private func poll(_ again: @escaping @Sendable @MainActor (MeetingModel) async -> Void) {
        polling?.cancel()
        polling = Task { [weak self, every] in
            try? await Task.sleep(for: every)
            guard !Task.isCancelled, let self else { return }
            await again(self)
        }
    }

    private func refresh() async {
        if let info = try? await meeting.info() { self.info = info }
        if case .inCall = stage { poll { await $0.refresh() } }
    }

    /// Stops waiting in the lobby.
    public func cancelWaiting() {
        polling?.cancel()
        stage = .ready
    }

    public func admit(_ who: [Int64], _ admit: Bool) async {
        await decided { try await $0.decide(who: who, admit: admit) }
    }

    public func setDoor(_ open: Bool) async {
        await decided { try await $0.setDoor(open: open) }
    }

    /// The meeting as Hearth gives it back; what it did not do is said, and
    /// the screen stays as it was.
    private func decided(_ ask: @MainActor (any TalkMeetingProtocol) async throws -> MeetingInfo) async {
        do {
            info = try await ask(meeting)
            error = nil
        } catch {
            self.error = CoreErrors.message(error)
        }
    }

    /// Shown as the microphone then is: one that could not be turned off is
    /// still heard, and said to be.
    public func toggleMicrophone() async {
        let on = !microphone
        microphone = on
        microphone = await media.setMicrophone(on)
        if microphone && !on {
            error = CallModel.notMuted
        } else if error == CallModel.notMuted {
            error = nil
        }
    }

    /// As the microphone: one that could not be turned off is still seen.
    public func toggleCamera() async {
        let on = !camera
        camera = on
        camera = await media.setCamera(on)
        if camera && !on {
            error = CallModel.cameraStillOn
        } else if error == CallModel.cameraStillOn {
            error = nil
        }
    }

    /// Hangs up. End for everyone: the organiser ends the meeting itself;
    /// the event's other Hearth people end its call (Hearth's
    /// talk-meeting-call-end). Hearth refusing that (403) leaves this
    /// person in the call and takes the choice away.
    public func leave(endForEveryone: Bool = false) async {
        let organising = info?.organising == true
        if endForEveryone, case .inCall(let callId) = stage {
            do {
                if organising {
                    try await meeting.end()
                } else if try await !meeting.endCall(callId: callId) {
                    endRefused = true
                    return
                }
            } catch {
                // Not ended: still in the call, to try again or leave.
                self.error = CoreErrors.message(error)
                return
            }
        }
        polling?.cancel()
        await media.leave()
        if case .inCall(let callId) = stage { try? await meeting.leave(callId: callId) }
        stage = .left
    }
}
