// A meeting by its link (Hearth's talk-meeting-*; docs/manual/user/talk.md,
// "Joining a meeting"), as the web's page does it: the meeting read, a name
// typed when the visitor is not signed in, Join with video or audio only,
// and the lobby: asking for the call is the knock, asked again every few
// seconds until someone lets the visitor in or turns them away. In the
// call, those who may let others in see who waits; the chat goes over the
// call's data channel (MeetingMedia).
//
// A meeting held on an outside service (plugNmeet, Zoom, ...) has no call
// here: the same lobby gives the service's own address, which the screen
// opens in the browser. This page stays behind it, with who waits.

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
    func setMicrophone(_ on: Bool) async
    func setCamera(_ on: Bool) async
    func leave() async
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
    /// An outside service's address to open now (the screen opens it and
    /// says `opened`): short-lived, never kept.
    public private(set) var open: URL?
    /// The meeting's screen is in front. An outside service's address is
    /// good for a short time and opens only from there: one that comes
    /// while it is not is let go, and asked for again.
    @ObservationIgnored public var visible = true
    /// An outside service is being asked: a second press asks nothing.
    @ObservationIgnored private var asking = false
    /// Hearth refused this person's End for everyone (403): not offered again.
    public private(set) var endRefused = false

    @ObservationIgnored private let meeting: any TalkMeetingProtocol
    @ObservationIgnored public let media: any MeetingMedia
    @ObservationIgnored private let every: Duration
    @ObservationIgnored private var polling: Task<Void, Never>?

    public init(meeting: any TalkMeetingProtocol, media: any MeetingMedia, every: Duration = .seconds(3)) {
        self.meeting = meeting
        self.media = media
        self.every = every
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
        if info?.service != nil && asking { return }
        self.video = video
        camera = video
        error = nil
        await knock()
    }

    private func knock() async {
        if let service = info?.service {
            await knock(at: service.id)
            return
        }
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

    /// The outside service `id` asked for: its address, or the lobby.
    private func knock(at id: String) async {
        asking = true
        defer { asking = false }
        let answer: MeetingServiceJoin
        do {
            answer = try await meeting.openService(service: id)
        } catch {
            // Cancelled in the lobby: the page is ready again already.
            if Task.isCancelled { return }
            self.error = CoreErrors.message(error)
            stage = .ready
            return
        }
        if Task.isCancelled { return }
        switch answer {
        case .open(let address):
            guard visible else {
                poll { await $0.knock() }
                return
            }
            stage = .ready
            open = URL(string: address)
        case .waiting:
            stage = .waiting
            poll { await $0.knock() }
        case .turnedAway: stage = .turnedAway
        }
    }

    /// The screen opened the outside service's address.
    public func opened() { open = nil }

    /// The meeting's page on the web (a service this build does not know).
    public var page: URL? { URL(string: meeting.page()) }

    /// Reads an outside service's meeting again every few seconds while its
    /// page is in front: who waits, whether it can be joined yet, its end.
    public func watch() async {
        while !Task.isCancelled {
            try? await Task.sleep(for: every)
            guard !Task.isCancelled, info?.service != nil else { continue }
            if case .gone = stage { continue }
            guard stage != .turnedAway, let now = try? await meeting.info(), !Task.isCancelled else { continue }
            info = now
            if now.ended {
                polling?.cancel()
                stage = Self.stage(of: now)
            }
        }
    }

    private func enter(callId: Int64, url: String, token: String) async {
        polling?.cancel()
        stage = .inCall(callId: callId)
        do {
            try await media.connect(url: url, token: token, video: video)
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
        if let info = try? await meeting.decide(who: who, admit: admit) { self.info = info }
    }

    public func setDoor(_ open: Bool) async {
        if let info = try? await meeting.setDoor(open: open) { self.info = info }
    }

    public func toggleMicrophone() async {
        microphone.toggle()
        await media.setMicrophone(microphone)
    }

    public func toggleCamera() async {
        camera.toggle()
        await media.setCamera(camera)
    }

    /// Hangs up. End for everyone: the organiser ends the meeting itself;
    /// the event's other Hearth people end its call (Hearth's
    /// talk-meeting-call-end). Hearth refusing that (403) leaves this
    /// person in the call and takes the choice away.
    public func leave(endForEveryone: Bool = false) async {
        let organising = info?.organising == true
        if endForEveryone, !organising, case .inCall(let callId) = stage,
           (try? await meeting.endCall(callId: callId)) == false {
            endRefused = true
            return
        }
        polling?.cancel()
        await media.leave()
        if case .inCall(let callId) = stage { try? await meeting.leave(callId: callId) }
        if endForEveryone && organising { try? await meeting.end() }
        stage = .left
    }
}
