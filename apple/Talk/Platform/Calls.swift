// Calls through the system: CallKit shows them as the phone's own calls
// (the lock screen, the Phone app's recents, the Dynamic Island), and
// PushKit's VoIP push will ring the phone when the app is closed. The
// media is LiveKit's (LiveKitMedia); a test build's sample calls use
// SampleMedia and leave CallKit out.

import AVFoundation
import CallKit
import Observation
import PushKit
import SwiftUI
import TalkKit

/// Starts, answers and ends calls for the views, through CallKit.
@MainActor
final class CallCenter: NSObject {
    private let app: TalkAppModel
    /// Makes the media for a new call.
    private let makeMedia: @MainActor () -> any CallMedia & CallStage
    /// The current call's video, for the call screen.
    private(set) var stage: (any CallStage)?
    /// CallKit's provider; nil in a test build's sample calls.
    private let provider: CXProvider?
    private let controller = CXCallController()
    /// The call CallKit knows, and Hearth's call it stands for.
    private var current: (uuid: UUID, roomId: Int64, video: Bool, title: String)?
    private var pending: IncomingCall?

    init(app: TalkAppModel, useCallKit: Bool, makeMedia: @escaping @MainActor () -> any CallMedia & CallStage) {
        self.app = app
        self.makeMedia = makeMedia
        if useCallKit {
            let config = CXProviderConfiguration()
            config.supportsVideo = true
            config.maximumCallGroups = 1
            config.maximumCallsPerCallGroup = 1
            config.supportedHandleTypes = [.generic]
            config.includesCallsInRecents = true
            provider = CXProvider(configuration: config)
        } else {
            provider = nil
        }
        super.init()
        provider?.setDelegate(self, queue: nil)
        app.onIncoming = { [weak self] invite in self?.incoming(invite) }
    }

    /// New media for a call, kept as the call screen's stage.
    private func media() -> any CallMedia {
        let m = makeMedia()
        stage = m
        return m
    }

    /// A call started from a chat's video or call button.
    func start(roomId: Int64, title: String, video: Bool) {
        guard current == nil else { return }
        guard provider != nil else {
            Task { await app.startCall(roomId: roomId, title: title, video: video, media: media()) }
            return
        }
        let uuid = UUID()
        current = (uuid, roomId, video, title)
        let action = CXStartCallAction(call: uuid, handle: CXHandle(type: .generic, value: title))
        action.isVideo = video
        controller.request(CXTransaction(action: action)) { [weak self] error in
            guard error != nil else { return }
            Task { @MainActor in self?.current = nil }
        }
    }

    /// The call screen's End button.
    func end() {
        guard let current, provider != nil else {
            Task { await app.call?.hangUp() }
            return
        }
        controller.request(CXTransaction(action: CXEndCallAction(call: current.uuid))) { _ in }
    }

    /// A call coming in while the app runs (Talk's call_incoming): the
    /// system's incoming call screen.
    private func incoming(_ invite: IncomingCall) {
        guard let provider, current == nil else { return }
        let uuid = UUID()
        current = (uuid, invite.roomId, invite.video, invite.callerName)
        pending = invite
        let update = CXCallUpdate()
        update.remoteHandle = CXHandle(type: .generic, value: invite.callerName)
        update.localizedCallerName = invite.callerName
        update.hasVideo = invite.video
        provider.reportNewIncomingCall(with: uuid, update: update) { [weak self] error in
            guard error != nil else { return }
            Task { @MainActor in self?.current = nil; self?.pending = nil }
        }
    }

    /// The call ended (either side): CallKit is told.
    func ended() {
        guard let current, let provider else { return }
        provider.reportCall(with: current.uuid, endedAt: Date(), reason: .remoteEnded)
        self.current = nil
    }
}

extension CallCenter: CXProviderDelegate {
    nonisolated func providerDidReset(_ provider: CXProvider) {
        Task { @MainActor in
            await app.call?.hangUp()
            current = nil
        }
    }

    // CallKit calls these on the main queue (setDelegate's queue is nil)
    // and its actions are not Sendable: each is handed on as is
    // (nonisolated(unsafe)) to the main actor's task that fulfils it.

    nonisolated func provider(_ provider: CXProvider, perform action: CXStartCallAction) {
        nonisolated(unsafe) let action = action
        Task { @MainActor in
            guard let current else { action.fail(); return }
            self.provider?.reportOutgoingCall(with: action.callUUID, startedConnectingAt: Date())
            await app.startCall(roomId: current.roomId, title: current.title, video: current.video, media: media())
            self.provider?.reportOutgoingCall(with: action.callUUID, connectedAt: Date())
            action.fulfill()
        }
    }

    nonisolated func provider(_ provider: CXProvider, perform action: CXAnswerCallAction) {
        nonisolated(unsafe) let action = action
        Task { @MainActor in
            await app.answer(media: media())
            pending = nil
            action.fulfill()
        }
    }

    nonisolated func provider(_ provider: CXProvider, perform action: CXEndCallAction) {
        nonisolated(unsafe) let action = action
        Task { @MainActor in
            if pending != nil {
                pending = nil
                await app.decline()
            } else {
                await app.call?.hangUp()
            }
            current = nil
            action.fulfill()
        }
    }

    nonisolated func provider(_ provider: CXProvider, perform action: CXSetMutedCallAction) {
        nonisolated(unsafe) let action = action
        Task { @MainActor in
            if let call = app.call, call.muted != action.isMuted { await call.toggleMuted() }
            action.fulfill()
        }
    }
}

/// VoIP push (PushKit): registered at start so the token is ready. Hearth
/// sends no VoIP push yet, so the token stays in the app
/// (``VoipPush/registerToken(_:)`` is where it will go to Hearth); a push
/// that does arrive must be shown as a call at once (the system's rule),
/// through Talk's own incoming call.
@MainActor
final class VoipPush: NSObject, PKPushRegistryDelegate {
    private let registry = PKPushRegistry(queue: .main)
    private let app: TalkAppModel
    /// The device's VoIP token, as hex.
    private(set) var token: String?

    init(app: TalkAppModel) {
        self.app = app
        super.init()
        registry.delegate = self
        registry.desiredPushTypes = [.voIP]
    }

    /// The one place the token goes to Hearth, once Hearth takes VoIP
    /// tokens (its push registration has no kind for them yet).
    private func registerToken(_ token: String) {
        self.token = token
    }

    nonisolated func pushRegistry(_ registry: PKPushRegistry, didUpdate credentials: PKPushCredentials, for type: PKPushType) {
        let hex = credentials.token.map { String(format: "%02x", $0) }.joined()
        MainActor.assumeIsolated { registerToken(hex) }
    }

    nonisolated func pushRegistry(_ registry: PKPushRegistry, didReceiveIncomingPushWith payload: PKPushPayload,
                                  for type: PKPushType, completion: @escaping () -> Void) {
        let p = payload.dictionaryPayload
        let invite = IncomingCall(callId: (p["call_id"] as? NSNumber)?.int64Value ?? 0, roomId: (p["room_id"] as? NSNumber)?.int64Value ?? 0,
                                callerId: (p["caller_id"] as? NSNumber)?.int64Value ?? 0, callerName: p["caller_name"] as? String ?? "Hearth Talk",
                                video: p["video"] as? Bool ?? false)
        MainActor.assumeIsolated {
            app.onIncoming(invite)
        }
        completion()
    }
}

/// A test build's sample call: the mockups' video stills stand for both
/// sides, the other side "joins" at once.
@MainActor
@Observable
final class SampleMedia: CallMedia, CallStage {
    @ObservationIgnored var changed: (@MainActor (CallMediaChange) -> Void)?
    private var camera = false
    private let sample: (String) -> URL?

    init(sample: @escaping (String) -> URL?) {
        self.sample = sample
    }

    var remoteVideo: AnyView? { sample("video_ada").map { AnyView(FileImage(url: $0, fill: true)) } }
    var localVideo: AnyView? { camera ? sample("video_me").map { AnyView(FileImage(url: $0, fill: true)) } : nil }

    func connect(_ join: CallTicket, microphone: Bool, camera: Bool) async throws {
        self.camera = camera
        changed?(.remote(present: true, video: true))
    }
    func leave() async {}
    func setMicrophone(_ on: Bool) async {}
    func setCamera(_ on: Bool) async { camera = on }
    func setSpeaker(_ on: Bool) {}
    func switchCamera() async {}
    func setKey(_ key: [UInt8], index: UInt32) {}
}

extension EnvironmentValues {
    /// Starts and ends calls (CallKit, or a test build's sample calls).
    @Entry var calls: CallCenter?
}
