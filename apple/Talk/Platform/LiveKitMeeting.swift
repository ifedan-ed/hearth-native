// A meeting's call over LiveKit: no frame encryption (a meeting has no
// end-to-end key; Hearth can see and hear it, as its page says), and the
// meeting's chat on the room's data channel in the web's format
// (web/src/screens/talk/call/chat.ts, topic hearth.chat):
// {"t":"m","id","text"} to everyone, and {"t":"h","msgs":[...]}, the chat
// so far, from the one in the call longest to a newcomer alone. A history
// is taken only from someone who was there before this device.

import Foundation
import LiveKit
import Observation
import SwiftUI
import TalkKit

@MainActor
@Observable
final class LiveKitMeeting: MeetingMedia, CallStage {
    private(set) var chat: [MeetChatLine] = []
    private(set) var unread = 0
    private var remoteTrack: VideoTrack?
    private var localTrack: VideoTrack?
    private(set) var effects = false
    @ObservationIgnored private var room: Room?
    @ObservationIgnored var lost: (@MainActor () async -> Void)?
    /// The room was joined: only then is its closing a loss.
    @ObservationIgnored private var joined = false
    @ObservationIgnored private var open = false
    /// Who was in the call before this device came.
    @ObservationIgnored private var earlier: Set<String> = []
    @ObservationIgnored private lazy var listener = Listener(owner: self)

    /// The web's topic and bounds.
    nonisolated private static let topic = "hearth.chat"
    private static let maxText = 2000
    private static let keep = 300

    var remoteVideo: AnyView? { remoteTrack.map { AnyView(SwiftUIVideoView($0, layoutMode: .fill)) } }
    var localVideo: AnyView? { localTrack.map { AnyView(SwiftUIVideoView($0, layoutMode: .fill, mirrorMode: .mirror)) } }
    /// A meeting's screen (MeetingView) shows one other person: no grid's tiles.
    func video(for id: String) -> AnyView? { nil }

    func connect(url: String, token: String, video: Bool) async throws {
        // Not the system's call: LiveKit handles the sound's session here.
        await CallAudio.shared.meeting(true)
        let room = Room(delegate: listener)
        self.room = room
        try await room.connect(url: url, token: token)
        joined = true
        earlier = Set(room.remoteParticipants.values.compactMap { $0.identity?.stringValue })
        try await room.localParticipant.setMicrophone(enabled: true)
        if video { try await setCameraOn(true) }
        remoteChanged()
    }

    /// The room closed. LiveKit mends a broken connection itself, so this
    /// is the other side's doing, or the connection given up.
    fileprivate func closed(_ which: Room) async {
        guard joined, which === room else { return }
        joined = false
        room = nil
        remoteTrack = nil
        localTrack = nil
        await CallAudio.shared.meeting(false)
        await lost?()
    }

    func leave() async {
        joined = false
        await room?.disconnect()
        await CallAudio.shared.meeting(false)
        room = nil
        remoteTrack = nil
        localTrack = nil
    }

    func setMicrophone(_ on: Bool) async -> Bool {
        guard let mine = room?.localParticipant else { return false }
        do {
            try await mine.setMicrophone(enabled: on)
            return on
        } catch {
            // LiveKit's own word: one that did not turn off is on.
            return mine.isMicrophoneEnabled()
        }
    }

    func setCamera(_ on: Bool) async -> Bool {
        guard let mine = room?.localParticipant else { return false }
        do {
            try await setCameraOn(on)
            return on
        } catch {
            // As the microphone: one that did not turn off is on.
            return mine.isCameraEnabled()
        }
    }

    private func setCameraOn(_ on: Bool) async throws {
        let options = await (on ? CameraEffects.options() : nil)
        let publication = try await room?.localParticipant.setCamera(enabled: on, captureOptions: options)
        localTrack = on ? publication?.track as? VideoTrack : nil
        effects = CameraEffects.offered(on: localTrack)
    }

    func chatSeen(_ open: Bool) {
        self.open = open
        if open { unread = 0 }
    }

    func say(_ text: String) async -> Bool {
        let t = String(text.trimmingCharacters(in: .whitespacesAndNewlines).prefix(Self.maxText))
        guard !t.isEmpty, let room else { return false }
        let id = UUID().uuidString.lowercased()
        guard let data = try? JSONSerialization.data(withJSONObject: ["t": "m", "id": id, "text": t]) else { return false }
        do {
            try await room.localParticipant.publish(data: data, options: DataPublishOptions(topic: Self.topic, reliable: true))
        } catch {
            return false
        }
        let me = room.localParticipant
        keep([MeetChatLine(id: id, from: me.identity?.stringValue ?? "", name: me.name ?? "", text: t,
                           atMs: Int64(Date().timeIntervalSince1970 * 1000), mine: true)], fresh: true)
        return true
    }

    /// A packet of the chat: a message, or a history for this device.
    fileprivate func received(_ data: Data, from participant: RemoteParticipant) {
        guard let m = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { return }
        let who = participant.identity?.stringValue ?? ""
        switch m["t"] as? String {
        case "m":
            guard let id = m["id"] as? String, let text = m["text"] as? String, !id.isEmpty, !text.isEmpty else { return }
            let name = participant.name.flatMap { $0.isEmpty ? nil : $0 } ?? who
            keep([MeetChatLine(id: id, from: who, name: name, text: String(text.prefix(Self.maxText)),
                               atMs: Int64(Date().timeIntervalSince1970 * 1000), mine: false)], fresh: true)
        case "h":
            guard earlier.contains(who), let msgs = m["msgs"] as? [[String: Any]] else { return }
            let me = room?.localParticipant.identity?.stringValue
            let lines = msgs.compactMap { x -> MeetChatLine? in
                guard let id = x["id"] as? String, let from = x["from"] as? String, let name = x["name"] as? String,
                      let text = x["text"] as? String, let at = x["at"] as? NSNumber else { return nil }
                return MeetChatLine(id: id, from: from, name: name, text: String(text.prefix(Self.maxText)), atMs: at.int64Value, mine: from == me)
            }
            keep(lines, fresh: false)
        default:
            break
        }
    }

    /// Adds lines not held yet, in time order; new ones count as unread
    /// while the chat is closed.
    private func keep(_ add: [MeetChatLine], fresh: Bool) {
        let have = Set(chat.map(\.id))
        let news = add.filter { !have.contains($0.id) }
        guard !news.isEmpty else { return }
        chat = Array((chat + news).sorted { $0.atMs < $1.atMs }.suffix(Self.keep))
        if fresh && !open { unread += news.filter { !$0.mine }.count }
    }

    /// Someone came: the one in the call longest hands them the chat.
    fileprivate func arrived(_ participant: RemoteParticipant) {
        remoteChanged()
        guard let room, let id = participant.identity, !chat.isEmpty else { return }
        let here = Set(room.remoteParticipants.values.compactMap { $0.identity?.stringValue })
        guard earlier.isDisjoint(with: here) else { return }
        let msgs = chat.map { ["id": $0.id, "from": $0.from, "name": $0.name, "text": $0.text, "at": $0.atMs] as [String: Any] }
        guard let data = try? JSONSerialization.data(withJSONObject: ["t": "h", "msgs": msgs]) else { return }
        Task {
            try? await room.localParticipant.publish(data: data, options: DataPublishOptions(destinationIdentities: [id], topic: Self.topic, reliable: true))
        }
    }

    fileprivate func departed(_ participant: RemoteParticipant) {
        if let id = participant.identity?.stringValue { earlier.remove(id) }
        remoteChanged()
    }

    /// The first remote camera on screen.
    fileprivate func remoteChanged() {
        remoteTrack = room?.remoteParticipants.values.lazy
            .compactMap { $0.videoTracks.first { $0.isSubscribed && !$0.isMuted }?.track as? VideoTrack }.first
    }

    /// LiveKit's delegate: it calls from its own queues; each report is
    /// passed to the main actor.
    private final class Listener: RoomDelegate, @unchecked Sendable {
        weak var owner: LiveKitMeeting?
        init(owner: LiveKitMeeting) { self.owner = owner }

        func room(_ room: Room, didDisconnectWithError error: LiveKitError?) {
            Task { @MainActor [weak owner] in await owner?.closed(room) }
        }
        func room(_ room: Room, participantDidConnect participant: RemoteParticipant) {
            Task { @MainActor [weak owner] in owner?.arrived(participant) }
        }
        func room(_ room: Room, participantDidDisconnect participant: RemoteParticipant) {
            Task { @MainActor [weak owner] in owner?.departed(participant) }
        }
        func room(_ room: Room, participant: RemoteParticipant, didSubscribeTrack publication: RemoteTrackPublication) {
            Task { @MainActor [weak owner] in owner?.remoteChanged() }
        }
        func room(_ room: Room, participant: RemoteParticipant, didUnsubscribeTrack publication: RemoteTrackPublication) {
            Task { @MainActor [weak owner] in owner?.remoteChanged() }
        }
        func room(_ room: Room, participant: RemoteParticipant?, didReceiveData data: Data, forTopic topic: String, encryptionType: EncryptionType) {
            guard topic == LiveKitMeeting.topic, let participant else { return }
            Task { @MainActor [weak owner] in owner?.received(data, from: participant) }
        }
    }
}
