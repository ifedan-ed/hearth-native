// A call's sound and video over LiveKit's Swift SDK: the room joined with
// Hearth's token, end-to-end encrypted with the call's media key (the raw
// 32 bytes as LiveKit's shared key, ratchet salt "LKFrameEncryptionKey",
// as the web's calls are), the microphone and camera, the loudspeaker.
// The data channel is under the same key (LiveKit's encryption options,
// as the web's), so the call's whiteboard and a host's broadcasts from
// the web open here; a move to a breakout room is a new room with the
// same key (CallModel.followBreakouts).

import AVFoundation
import LiveKit
import Observation
import os
import SwiftUI
import TalkKit

/// What the call screen draws: the other side's video and one's own.
@MainActor
protocol CallStage: AnyObject {
    /// The other side's video (nil: their photo stands in).
    var remoteVideo: AnyView? { get }
    /// One's own camera (nil while it is off).
    var localVideo: AnyView? { get }
    /// One of the others' cameras, by LiveKit identity (a group call's grid).
    func video(for id: String) -> AnyView?
    /// The system's video effects can be had on one's own camera (CameraEffects).
    var effects: Bool { get }
}

@MainActor
@Observable
final class LiveKitMedia: CallMedia, CallStage {
    @ObservationIgnored var changed: (@MainActor (CallMediaChange) -> Void)?
    @ObservationIgnored var received: (@MainActor (String, [UInt8], String?) -> Void)?
    /// When the call's sound may run (nil with no CallKit).
    @ObservationIgnored private let sound: CallSound?

    /// This phone's screen in the call.
    @ObservationIgnored private let screen = ScreenShare()

    init(sound: CallSound?) {
        self.sound = sound
        screen.changed = { [weak self] change in
            switch change {
            case .on: self?.changed?(.sharing(true))
            case .off: self?.changed?(.sharing(false))
            case .failed: self?.changed?(.sharingFailed)
            }
        }
    }

    /// The microphone and camera as last set, for a move to another room.
    @ObservationIgnored private var microphoneOn = true
    @ObservationIgnored private var cameraOn = false
    /// Controls used while connecting set the choices for first publish.
    @ObservationIgnored private var ready = false
    @ObservationIgnored private var ending = false
    private var remoteTrack: VideoTrack?
    private var localTrack: VideoTrack?
    private(set) var effects = false
    /// Each other person's camera by identity.
    private var cameras: [String: VideoTrack] = [:]
    @ObservationIgnored private var room: Room?
    @ObservationIgnored private var keys: BaseKeyProvider?
    @ObservationIgnored private lazy var listener = Listener(owner: self)
    /// The tracks LiveKit was asked to measure (receivedBytes).
    @ObservationIgnored private var measured = Set<ObjectIdentifier>()

    /// The other side's picture, named for VoiceOver (and the live
    /// check): their shared screen or their camera.
    var remoteVideo: AnyView? {
        remoteTrack.map { track in
            AnyView(SwiftUIVideoView(track, layoutMode: track.source == .screenShareVideo ? .fit : .fill)
                .accessibilityElement()
                .accessibilityLabel(track.source == .screenShareVideo ? "Shared screen" : "Camera")
                .accessibilityIdentifier("call.remote"))
        }
    }
    var localVideo: AnyView? { localTrack.map { AnyView(SwiftUIVideoView($0, layoutMode: .fill, mirrorMode: .mirror)) } }
    func video(for id: String) -> AnyView? { cameras[id].map { AnyView(SwiftUIVideoView($0, layoutMode: .fill)) } }

    func connect(_ join: CallTicket, microphone: Bool, camera: Bool) async throws {
        let keys = BaseKeyProvider(options: KeyProviderOptions(sharedKey: true))
        keys.setKey(keyData: Data(join.key), index: Int32(join.keyIndex))
        self.keys = keys
        try await open(url: join.url, token: join.token, microphone: microphone, camera: camera)
    }

    /// Joins one LiveKit room of the call with the keys held.
    private func open(url: String, token: String, microphone: Bool, camera: Bool) async throws {
        guard let keys, !ending else { return }
        let room = Room(delegate: listener, roomOptions: Self.options(keys))
        self.room = room
        microphoneOn = microphone
        cameraOn = camera
        // LiveKit's sound held off first: joined with it free, LiveKit
        // starts it before CallKit activated the session, and fails.
        await sound?.ready()
        guard !ending, self.room === room else { return }
        try await room.connect(url: url, token: token)
        // A hang-up can finish while connect is suspended. If leave
        // already detached this room, release the late connection too.
        guard self.room === room else {
            await room.disconnect()
            return
        }
        guard !ending else { return }
        ready = true
        screen.join(room)
        // No microphone never fails the call either: the others are heard.
        await publishMicrophone()
        guard !ending, self.room === room else { return }
        // A camera that cannot start never fails the call: before, a video
        // call ended at once where the camera was taken or missing (another
        // app holding it, or a simulator).
        if cameraOn { await setCamera(true) }
        guard !ending, self.room === room else { return }
        // Someone already there (answering a call): shown at once.
        remoteChanged(room.remoteParticipants.values.first)
    }

    /// A room's settings, as the web's (Hearth web call/live.ts
    /// roomOptions): adaptive streams take only the layer a view's size
    /// needs and dynacast sends only the layers someone watches. Speech
    /// without RED: LiveKit cannot strip RED from encrypted audio, so a
    /// browser that takes plain audio alone heard nothing from this phone
    /// (Maintainer's call of 2026-12-13; the web's client leaves RED out
    /// under frame encryption too, and Hearth's LiveKit now refuses it).
    private static func options(_ keys: BaseKeyProvider) -> RoomOptions {
        RoomOptions(defaultScreenShareCaptureOptions: ScreenShare.options,
                    defaultAudioPublishOptions: AudioPublishOptions(red: false),
                    adaptiveStream: true, dynacast: true,
                    encryptionOptions: EncryptionOptions(keyProvider: keys))
    }

    func move(url: String, token: String) async throws {
        guard !ending else { return }
        // The old room is let go first, so its leaving is not the call's
        // end here (the listener hears only the room held).
        // A shared screen does not go along to the next room's people.
        screen.leave()
        let was = room
        ready = false
        room = nil
        localTrack = nil
        await was?.disconnect()
        try await open(url: url, token: token, microphone: microphoneOn, camera: cameraOn)
    }

    func send(_ data: [UInt8], topic: String, to: String?) async {
        let options = DataPublishOptions(destinationIdentities: to.map { [Participant.Identity(from: $0)] } ?? [], topic: topic, reliable: true)
        _ = try? await room?.localParticipant.publish(data: Data(data), options: options)
    }

    func isFirst(besides asker: String) -> Bool {
        // To the second, as the web and Android know it.
        func joined(_ p: Participant) -> Int? { p.joinedAt.map { Int($0.timeIntervalSince1970) } }
        guard let room, let mine = joined(room.localParticipant), let me = room.localParticipant.identity?.stringValue else { return false }
        return !room.remoteParticipants.values.contains { p in
            let id = p.identity?.stringValue ?? ""
            let theirs = joined(p) ?? .max
            return id != asker && (theirs < mine || (theirs == mine && id < me))
        }
    }

    /// What came in so far: the others' tracks (a few: any of them moving
    /// shows the connection alive) and the transports' own, which carry
    /// the server's reports on what this phone sends, so the others'
    /// network failing is not taken for this phone's. LiveKit reads each
    /// track's statistics once a second once asked to, and asked once:
    /// asking again restarts its one-second timer, and asked every half
    /// second (each sample) the timer never fired, the figures never came
    /// and the call said Reconnecting all along (Maintainer's call of
    /// 2026-12-13). Nil while nothing is expected (nobody else, or nobody
    /// sending and nothing sent) or nothing is measured yet.
    func receivedBytes() async -> UInt64? {
        guard let room, !room.remoteParticipants.isEmpty else { return nil }
        let theirs = room.remoteParticipants.values.flatMap { $0.trackPublications.values }
            .filter { $0.isSubscribed && !$0.isMuted }
            .sorted { $0.kind == .audio && $1.kind != .audio }
            .prefix(4).compactMap(\.track)
        let mine = room.localParticipant.trackPublications.values.filter { $0.source == .microphone || $0.source == .camera }.compactMap(\.track)
        let tracks = Array(theirs) + mine
        guard !tracks.isEmpty, !(theirs.isEmpty && !room.localParticipant.isMicrophoneEnabled()) else { return nil }
        var bytes: UInt64?
        var transports = Set<String>()
        for track in tracks {
            if measured.insert(ObjectIdentifier(track)).inserted { await track.set(reportStatistics: true) }
            guard let stats = track.statistics else { continue }
            bytes = (bytes ?? 0) + stats.inboundRtpStream.reduce(0) { $0 + ($1.bytesReceived ?? 0) }
            if let t = stats.transportStats, transports.insert(t.id).inserted { bytes = (bytes ?? 0) + (t.bytesReceived ?? 0) }
        }
        #if HEARTH_TEST_SEAMS
        samples += 1
        if samples % 4 == 1 { figures(room) }
        #endif
        return bytes
    }

    #if HEARTH_TEST_SEAMS
    /// The samples taken, for the test builds' figures.
    @ObservationIgnored private var samples = 0
    private static let log = Logger(subsystem: "com.danvics.hearth.talk", category: "figures")

    /// Test builds only: what the call carried so far, every two seconds,
    /// one line in the log (subsystem com.danvics.hearth.talk, category
    /// figures) for the live check (ci/apple/talk-live.sh streams it): the
    /// others' sound and pictures received and this phone's sent, in
    /// bytes, the picture's size and frames a second, the sources
    /// subscribed, as LiveKitEngine's HearthCall line on Android.
    private func figures(_ room: Room) {
        let theirs = room.remoteParticipants.values.flatMap { $0.trackPublications.values }.filter(\.isSubscribed)
        let mine = room.localParticipant.trackPublications.values
        func inbound(_ kind: Track.Kind) -> [InboundRtpStreamStatistics] {
            theirs.filter { $0.kind == kind }.compactMap(\.track?.statistics).flatMap(\.inboundRtpStream)
        }
        func sent(_ kind: Track.Kind) -> UInt64 {
            mine.filter { $0.kind == kind }.compactMap(\.track?.statistics).flatMap(\.outboundRtpStream).reduce(0) { $0 + ($1.bytesSent ?? 0) }
        }
        let video = inbound(.video).max { ($0.frameWidth ?? 0) < ($1.frameWidth ?? 0) }
        let sources = theirs.map { "\($0.source)" }.sorted().joined(separator: ",")
        let line = "fig ain=\(inbound(.audio).reduce(0) { $0 + ($1.bytesReceived ?? 0) }) aout=\(sent(.audio))"
            + " vin=\(inbound(.video).reduce(0) { $0 + ($1.bytesReceived ?? 0) }) vout=\(sent(.video))"
            + " w=\(video?.frameWidth ?? 0) h=\(video?.frameHeight ?? 0) fps=\(video?.framesPerSecond ?? 0)"
            + " src=\(sources.isEmpty ? "-" : sources)"
        Self.log.notice("\(line, privacy: .public)")
    }
    #endif

    func shareScreen() {
        guard ready else { return }
        screen.ask()
    }

    func stopSharing() { screen.stop() }

    fileprivate func publicationsChanged(_ which: Room) {
        guard which === room else { return }
        screen.look()
    }

    func stopConnecting() {
        ending = true
        ready = false
    }

    func leave() async {
        // Let go first, as move does: the room's own leaving is then not
        // reported as a lost connection (the listener hears only the room
        // held).
        let was = room
        stopConnecting()
        screen.leave()
        room = nil
        keys = nil
        cameras = [:]
        remoteTrack = nil
        localTrack = nil
        measured = []
        await was?.disconnect()
    }

    func setMicrophone(_ on: Bool) async {
        microphoneOn = on
        guard ready else { return }
        await publishMicrophone()
    }

    /// The microphone as chosen, asked for first where it was not yet.
    private func publishMicrophone() async {
        guard let room else { return }
        if microphoneOn {
            let before = access(.microphone)
            let allowed = await CallPermission.ask(.microphone)
            guard ready, self.room === room else { return }
            guard allowed else {
                microphoneOn = false
                changed?(.notAllowed(.microphone))
                return
            }
            // Allowed only now: the sound began without it.
            if before != .allowed {
                sound?.retry()
                await sound?.ready()
            }
        }
        guard ready, self.room === room else { return }
        let on = microphoneOn
        do {
            try await room.localParticipant.setMicrophone(enabled: on)
        } catch {
            guard ready, self.room === room, microphoneOn == on else { return }
            guard on else {
                // LiveKit's own word: one that did not turn off is on.
                guard room.localParticipant.isMicrophoneEnabled() else { return }
                Self.calls.error("the microphone did not turn off: \(String(describing: error), privacy: .public)")
                microphoneOn = true
                changed?(.muteFailed)
                return
            }
            Self.calls.error("the microphone did not start: \(String(describing: error), privacy: .public)")
            microphoneOn = false
            changed?(.microphoneFailed)
        }
    }

    func access(_ device: CallDevice) -> CallAccess { CallPermission.access(device) }

    private static let calls = Logger(subsystem: "com.danvics.hearth.talk", category: "calls")

    func setCamera(_ on: Bool) async {
        cameraOn = on
        guard ready, let room else { return }
        if on {
            let allowed = await CallPermission.ask(.camera)
            guard ready, self.room === room, cameraOn else { return }
            guard allowed else {
                cameraOn = false
                changed?(.notAllowed(.camera))
                return
            }
        }
        do {
            let options = await (on ? CameraEffects.options() : nil)
            guard ready, self.room === room, cameraOn == on else { return }
            let publication = try await self.room?.localParticipant.setCamera(enabled: on, captureOptions: options)
            guard ready, self.room === room, cameraOn == on else { return }
            localTrack = on ? publication?.track as? VideoTrack : nil
            effects = CameraEffects.offered(on: localTrack)
        } catch {
            guard ready, self.room === room, cameraOn == on else { return }
            if !on, room.localParticipant.isCameraEnabled() {
                // LiveKit's own word: one that did not turn off is on.
                cameraOn = true
                changed?(.cameraOffFailed)
                return
            }
            cameraOn = false
            localTrack = nil
            if on { changed?(.cameraFailed) }
        }
    }

    func setSpeaker(_ on: Bool) {
        sound?.setSpeaker(on)
    }

    func switchCamera() async {
        guard let track = localTrack as? LocalVideoTrack, let capturer = track.capturer as? CameraCapturer else { return }
        let other: AVCaptureDevice.Position = capturer.position == .front ? .back : .front
        _ = try? await capturer.set(options: CameraEffects.options(other))
        guard localTrack === track else { return }
        effects = CameraEffects.offered(on: track)
    }

    func setKey(_ key: [UInt8], index: UInt32) {
        keys?.setKey(keyData: Data(key), index: Int32(index))
    }

    /// The other side joined, left, or turned their camera on or off;
    /// and everyone else, for a group call's grid.
    fileprivate func remoteChanged(_ participant: RemoteParticipant?) {
        guard !ending, room != nil else { return }
        let video = participant.flatMap(Self.picture(of:))
        remoteTrack = video
        changed?(.remote(present: participant != nil, video: video != nil))
        peopleChanged()
    }

    /// The picture of someone to show: their shared screen while they share
    /// one (the web's Share screen), else their camera. The first
    /// subscribed video was taken before, so a shared screen showed or not
    /// by the order LiveKit happened to list the tracks in.
    private static func picture(of p: RemoteParticipant) -> VideoTrack? {
        func from(_ source: Track.Source) -> VideoTrack? {
            p.videoTracks.first { $0.source == source && $0.isSubscribed && !$0.isMuted }?.track as? VideoTrack
        }
        return from(.screenShareVideo) ?? from(.camera)
    }

    fileprivate func peopleChanged() {
        guard let room else { return }
        let others = Array(room.remoteParticipants.values)
        var found: [String: VideoTrack] = [:]
        let people = others.map { p in
            let id = p.identity?.stringValue ?? ""
            let camera = Self.picture(of: p)
            if let camera { found[id] = camera }
            return CallPerson(id: id, name: p.name.flatMap { $0.isEmpty ? nil : $0 } ?? id, video: camera != nil,
                              speaking: p.isSpeaking, lastSpokeAt: p.lastSpokeAt)
        }
        cameras = found
        changed?(.people(people))
        changed?(.shares(Set(others.flatMap { $0.trackPublications.values }.filter { $0.source == .screenShareVideo }.map(\.sid.stringValue))))
    }

    fileprivate func reconnecting(_ on: Bool) {
        changed?(.reconnecting(on))
    }

    fileprivate func disconnected(_ which: Room) {
        guard which === room else { return }
        changed?(.disconnected)
    }

    fileprivate func data(_ which: Room, topic: String, _ bytes: Data, from: String?) {
        guard which === room else { return }
        received?(topic, [UInt8](bytes), from)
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
        func room(_ room: Room, participant: RemoteParticipant, didPublishTrack publication: RemoteTrackPublication) {
            Task { @MainActor [weak owner] in owner?.peopleChanged() }
        }
        func room(_ room: Room, participant: RemoteParticipant, didSubscribeTrack publication: RemoteTrackPublication) { report(participant) }
        func room(_ room: Room, participant: RemoteParticipant, didUnsubscribeTrack publication: RemoteTrackPublication) { report(participant) }
        func room(_ room: Room, participant: LocalParticipant, didPublishTrack publication: LocalTrackPublication) {
            Task { @MainActor [weak owner] in owner?.publicationsChanged(room) }
        }
        func room(_ room: Room, participant: LocalParticipant, didUnpublishTrack publication: LocalTrackPublication) {
            Task { @MainActor [weak owner] in owner?.publicationsChanged(room) }
        }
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
            let from = participant.map { $0.identity?.stringValue ?? "" }
            Task { @MainActor [weak owner] in owner?.data(room, topic: topic, data, from: from) }
        }
        func room(_ room: Room, didStartReconnectWithMode reconnectMode: ReconnectMode) {
            Task { @MainActor [weak owner] in owner?.reconnecting(true) }
        }
        func room(_ room: Room, didCompleteReconnectWithMode reconnectMode: ReconnectMode) {
            Task { @MainActor [weak owner] in owner?.reconnecting(false) }
        }
        func room(_ room: Room, didUpdateSpeakingParticipants participants: [Participant]) {
            Task { @MainActor [weak owner] in owner?.peopleChanged() }
        }
        func room(_ room: Room, participant: Participant, didUpdateName name: String) {
            Task { @MainActor [weak owner] in owner?.peopleChanged() }
        }

        private func report(_ participant: RemoteParticipant) {
            Task { @MainActor [weak owner] in owner?.remoteChanged(participant) }
        }
    }
}
