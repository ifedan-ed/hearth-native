// A call's sound and video over LiveKit's Swift SDK: the room joined with
// Hearth's token, end-to-end encrypted with the call's media key (the raw
// 32 bytes as LiveKit's shared key, ratchet salt "LKFrameEncryptionKey",
// as the web's calls are), the microphone and camera, the loudspeaker.
// The data channel is under the same key (LiveKit's encryption options,
// as the web's), so the call's whiteboard and a host's broadcasts from
// the web open here; a move to a breakout room is a new room with the
// same key (CallModel.followBreakouts).

import LiveKit
import Observation
import SwiftUI
import TalkKit

/// What the call screen draws: the other side's video and one's own.
@MainActor
protocol CallStage: AnyObject {
    /// The other side's video (nil: their photo stands in).
    var remoteVideo: AnyView? { get }
    /// One's own camera (nil while it is off).
    var localVideo: AnyView? { get }
}

@MainActor
@Observable
final class LiveKitMedia: CallMedia, CallStage {
    @ObservationIgnored var changed: (@MainActor (CallMediaChange) -> Void)?
    @ObservationIgnored var received: (@MainActor (String, [UInt8], Bool) -> Void)?
    /// The microphone and camera as last set, for a move to another room.
    @ObservationIgnored private var microphoneOn = true
    @ObservationIgnored private var cameraOn = false
    private var remoteTrack: VideoTrack?
    private var localTrack: VideoTrack?
    @ObservationIgnored private var room: Room?
    @ObservationIgnored private var keys: BaseKeyProvider?
    @ObservationIgnored private lazy var listener = Listener(owner: self)

    var remoteVideo: AnyView? { remoteTrack.map { AnyView(SwiftUIVideoView($0, layoutMode: .fill)) } }
    var localVideo: AnyView? { localTrack.map { AnyView(SwiftUIVideoView($0, layoutMode: .fill, mirrorMode: .mirror)) } }

    func connect(_ join: CallTicket, microphone: Bool, camera: Bool) async throws {
        let keys = BaseKeyProvider(options: KeyProviderOptions(sharedKey: true))
        keys.setKey(keyData: Data(join.key), index: Int32(join.keyIndex))
        self.keys = keys
        try await open(url: join.url, token: join.token, microphone: microphone, camera: camera)
    }

    /// Joins one LiveKit room of the call with the keys held.
    private func open(url: String, token: String, microphone: Bool, camera: Bool) async throws {
        guard let keys else { return }
        let room = Room(delegate: listener, roomOptions: RoomOptions(encryptionOptions: EncryptionOptions(keyProvider: keys)))
        self.room = room
        microphoneOn = microphone
        cameraOn = camera
        try await room.connect(url: url, token: token)
        try await room.localParticipant.setMicrophone(enabled: microphone)
        if camera { try await setCameraOn(true) }
        // Someone already there (answering a call): shown at once.
        remoteChanged(room.remoteParticipants.values.first)
    }

    func move(url: String, token: String) async throws {
        // The old room is let go first, so its leaving is not the call's
        // end here (the listener hears only the room held).
        let was = room
        room = nil
        localTrack = nil
        await was?.disconnect()
        try await open(url: url, token: token, microphone: microphoneOn, camera: cameraOn)
    }

    func send(_ data: [UInt8], topic: String) async {
        _ = try? await room?.localParticipant.publish(data: Data(data), options: DataPublishOptions(topic: topic, reliable: true))
    }

    func leave() async {
        await room?.disconnect()
        room = nil
        remoteTrack = nil
        localTrack = nil
    }

    func setMicrophone(_ on: Bool) async {
        microphoneOn = on
        _ = try? await room?.localParticipant.setMicrophone(enabled: on)
    }

    func setCamera(_ on: Bool) async {
        try? await setCameraOn(on)
    }

    func setSpeaker(_ on: Bool) {
        AudioManager.shared.isSpeakerOutputPreferred = on
    }

    func switchCamera() async {
        guard let track = localTrack as? LocalVideoTrack, let capturer = track.capturer as? CameraCapturer else { return }
        _ = try? await capturer.switchCameraPosition()
    }

    func setKey(_ key: [UInt8], index: UInt32) {
        keys?.setKey(keyData: Data(key), index: Int32(index))
    }

    private func setCameraOn(_ on: Bool) async throws {
        cameraOn = on
        let publication = try await room?.localParticipant.setCamera(enabled: on)
        localTrack = on ? publication?.track as? VideoTrack : nil
    }

    /// The other side joined, left, or turned their camera on or off.
    fileprivate func remoteChanged(_ participant: RemoteParticipant?) {
        let video = participant?.videoTracks.first { $0.isSubscribed && !$0.isMuted }?.track as? VideoTrack
        remoteTrack = video
        changed?(.remote(present: participant != nil, video: video != nil))
    }

    fileprivate func disconnected(_ which: Room) {
        guard which === room else { return }
        changed?(.disconnected)
    }

    fileprivate func data(_ which: Room, topic: String, _ bytes: Data, fromSomeone: Bool) {
        guard which === room else { return }
        received?(topic, [UInt8](bytes), fromSomeone)
    }

    /// LiveKit's delegate: it calls from its own queues; each report is
    /// passed to the main actor.
    private final class Listener: RoomDelegate, @unchecked Sendable {
        weak var owner: LiveKitMedia?
        init(owner: LiveKitMedia) { self.owner = owner }

        func room(_ room: Room, participantDidConnect participant: RemoteParticipant) { report(participant) }
        func room(_ room: Room, participantDidDisconnect participant: RemoteParticipant) {
            Task { @MainActor [weak owner] in owner?.remoteChanged(room.remoteParticipants.values.first) }
        }
        func room(_ room: Room, participant: RemoteParticipant, didSubscribeTrack publication: RemoteTrackPublication) { report(participant) }
        func room(_ room: Room, participant: RemoteParticipant, didUnsubscribeTrack publication: RemoteTrackPublication) { report(participant) }
        func room(_ room: Room, participant: Participant, trackPublication: TrackPublication, didUpdateIsMuted isMuted: Bool) {
            guard let remote = participant as? RemoteParticipant else { return }
            report(remote)
        }
        func room(_ room: Room, didDisconnectWithError error: LiveKitError?) {
            Task { @MainActor [weak owner] in owner?.disconnected(room) }
        }
        /// A data packet: participant is nil for Hearth's own and for a
        /// host's hidden broadcast relay (never someone in the room).
        func room(_ room: Room, participant: RemoteParticipant?, didReceiveData data: Data, forTopic topic: String, encryptionType: EncryptionType) {
            let someone = participant != nil
            Task { @MainActor [weak owner] in owner?.data(room, topic: topic, data, fromSomeone: someone) }
        }

        private func report(_ participant: RemoteParticipant) {
            Task { @MainActor [weak owner] in owner?.remoteChanged(participant) }
        }
    }
}
