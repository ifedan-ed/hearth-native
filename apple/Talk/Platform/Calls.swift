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
import os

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
    /// The outgoing call was reported connected (once per call).
    private var connected = false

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
        app.onRingEnded = { [weak self] callId in self?.ringEnded(callId) }
    }

    /// The call ringing here is Hearth's `callId`.
    func ringing(callId: Int64) -> Bool {
        pending?.callId == callId
    }

    /// There is one system call slot, including while its transaction
    /// is waiting for CallKit and no call screen has appeared yet.
    var busy: Bool { current != nil || app.call != nil }

    /// A pushed call was answered elsewhere or ended: the ringing stops.
    private func ringEnded(_ callId: Int64) {
        guard let current, pending?.callId == callId, let provider else { return }
        provider.reportCall(with: current.uuid, endedAt: Date(), reason: .answeredElsewhere)
        self.current = nil
        pending = nil
    }

    /// A VoIP push about the call this device is in (its own, started or
    /// answered here: Hearth tells every member's devices when it is
    /// answered or ends, the caller's too). iOS wants a call reported for
    /// every VoIP push; reported against the call CallKit already holds,
    /// it is refused as a call that exists and shows nothing, where a new
    /// report would flash an incoming call on the caller's own phone.
    /// False when this device holds no such call.
    func reportHeld(callId: Int64) -> Bool {
        guard let current, let provider, app.call?.callId == callId || pending?.callId == callId else { return false }
        let update = CXCallUpdate()
        update.remoteHandle = CXHandle(type: .generic, value: current.title)
        provider.reportNewIncomingCall(with: current.uuid, update: update) { _ in }
        return true
    }

    /// A VoIP push for no call ringing here: iOS still wants a call
    /// reported for it, so one is reported and ended at once.
    func reportEnded() {
        guard let provider else { return }
        let uuid = UUID()
        let update = CXCallUpdate()
        update.remoteHandle = CXHandle(type: .generic, value: "Hearth Talk")
        provider.reportNewIncomingCall(with: uuid, update: update) { _ in
            provider.reportCall(with: uuid, endedAt: Date(), reason: .remoteEnded)
        }
    }

    /// New media for a call, kept as the call screen's stage.
    private func media() -> any CallMedia {
        let m = makeMedia()
        stage = m
        return m
    }

    /// A call started from a chat's video or call button.
    func start(roomId: Int64, title: String, video: Bool) {
        guard !busy, app.incoming == nil else { return }
        guard provider != nil else {
            Task { await app.startCall(roomId: roomId, title: title, video: video, media: media()) }
            return
        }
        let uuid = UUID()
        current = (uuid, roomId, video, title)
        connected = false
        let action = CXStartCallAction(call: uuid, handle: CXHandle(type: .generic, value: title))
        action.isVideo = video
        controller.request(CXTransaction(action: action)) { [weak self] error in
            let outcome = error.map { "refused: \($0)" } ?? "asked"
            Self.log.notice("CallKit start call: \(outcome, privacy: .public)")
            guard error != nil else { return }
            Task { @MainActor in
                if self?.current?.uuid == uuid { self?.current = nil }
            }
        }
    }

    /// The call screen's End button.
    func end() {
        guard let current, provider != nil else {
            Task { await app.call?.hangUp() }
            return
        }
        Self.log.notice("CallKit end requested by app")
        controller.request(CXTransaction(action: CXEndCallAction(call: current.uuid))) { _ in }
    }

    /// A call coming in while the app runs (Talk's call_incoming): the
    /// system's incoming call screen.
    private func incoming(_ invite: IncomingCall) {
        // One call at a time: never while a call of this device's own is
        // being started or is on (the core already leaves out calls this
        // person or device started).
        guard let provider else { return }
        guard !busy else { app.ringStopped(invite.callId); return }
        let uuid = UUID()
        current = (uuid, invite.roomId, invite.video, invite.callerName)
        pending = invite
        let update = CXCallUpdate()
        update.remoteHandle = CXHandle(type: .generic, value: invite.callerName)
        update.localizedCallerName = invite.callerName
        update.hasVideo = invite.video
        provider.reportNewIncomingCall(with: uuid, update: update) { [weak self] error in
            let outcome = error.map { "refused: \($0)" } ?? "ringing \(invite.callerName)"
            Self.log.notice("CallKit incoming call \(invite.callId, privacy: .public): \(outcome, privacy: .public)")
            Task { @MainActor in
                guard self?.current?.uuid == uuid else { return }
                CallKitOutcome.shared.last = outcome
                guard error != nil else { return }
                self?.current = nil
                self?.pending = nil
                self?.app.ringStopped(invite.callId)
            }
        }
    }

    nonisolated private static let log = Logger(subsystem: "com.danvics.hearth.talk", category: "calls")

    /// The other side joined a call started here: CallKit shows it as
    /// connected from now, and counts from now. Told at the start, as it
    /// was, the phone showed a call nobody had answered as answered
    /// ("it picks itself", Maintainer, 2026-12-06). A call answered here is
    /// connected by its answer.
    func answered() {
        guard let current, let provider, app.call?.outgoing == true, !connected else { return }
        Self.log.notice("CallKit call connected")
        connected = true
        provider.reportOutgoingCall(with: current.uuid, connectedAt: Date())
    }

    /// The call ended (either side): CallKit is told.
    func ended() {
        guard let current, let provider else { return }
        Self.log.notice("CallKit call ended (told)")
        provider.reportCall(with: current.uuid, endedAt: Date(), reason: .remoteEnded)
        self.current = nil
    }
}

extension CallCenter: CXProviderDelegate {
    nonisolated func provider(_ provider: CXProvider, timedOutPerforming action: CXAction) {
        Self.log.notice("CallKit timed out: \(String(describing: type(of: action)), privacy: .public)")
    }

    nonisolated func providerDidReset(_ provider: CXProvider) {
        Self.log.notice("CallKit reset: the call hung up")
        Task { @MainActor in
            current = nil
            if let pending { app.ringStopped(pending.callId) }
            pending = nil
            await app.call?.hangUp()
        }
    }

    // CallKit calls these on the main queue (setDelegate's queue is nil)
    // and its actions are not Sendable: each is handed on as is
    // (nonisolated(unsafe)) to the main actor's task that fulfils it.

    nonisolated func provider(_ provider: CXProvider, perform action: CXStartCallAction) {
        nonisolated(unsafe) let action = action
        Task { @MainActor in
            guard let current, current.uuid == action.callUUID, pending == nil else { action.fail(); return }
            self.provider?.reportOutgoingCall(with: action.callUUID, startedConnectingAt: Date())
            Self.log.notice("CallKit start action: joining")
            await app.startCall(roomId: current.roomId, title: current.title, video: current.video, media: media())
            guard self.current?.uuid == action.callUUID else { action.fail(); return }
            // Not "connected" yet: only this side is in the call. The
            // system is told when the other side joins (answered()).
            Self.log.notice("CallKit start action fulfilled")
            action.fulfill()
        }
    }

    nonisolated func provider(_ provider: CXProvider, perform action: CXAnswerCallAction) {
        nonisolated(unsafe) let action = action
        Task { @MainActor in
            guard current?.uuid == action.callUUID, let invite = pending,
                  app.incoming?.callId == invite.callId else { action.fail(); return }
            // End can arrive while answer awaits the network. From here
            // it hangs up that call, never declines the spent invitation.
            pending = nil
            await app.answer(media: media())
            guard current?.uuid == action.callUUID else { action.fail(); return }
            action.fulfill()
        }
    }

    nonisolated func provider(_ provider: CXProvider, perform action: CXEndCallAction) {
        // Logged: a call ending by the system's word (an action that timed
        // out, the call screen's End) is told from one ending by the app's.
        Self.log.notice("CallKit end action")
        nonisolated(unsafe) let action = action
        Task { @MainActor in
            // An action can belong to a prior call or to a push reported
            // and ended at once. It must not end the call on screen.
            guard current?.uuid == action.callUUID else {
                Self.log.notice("CallKit end for a different call")
                action.fail()
                return
            }
            current = nil
            if pending != nil {
                pending = nil
                await app.decline()
            } else {
                await app.call?.hangUp()
            }
            action.fulfill()
        }
    }

    // The call's audio session: the ringback plays in it once active.
    nonisolated func provider(_ provider: CXProvider, didActivate audioSession: AVAudioSession) {
        Task { @MainActor in Ringback.shared.audio(active: true) }
    }

    nonisolated func provider(_ provider: CXProvider, didDeactivate audioSession: AVAudioSession) {
        Task { @MainActor in Ringback.shared.audio(active: false) }
    }

    nonisolated func provider(_ provider: CXProvider, perform action: CXSetMutedCallAction) {
        nonisolated(unsafe) let action = action
        Task { @MainActor in
            guard current?.uuid == action.callUUID else { action.fail(); return }
            if let call = app.call, call.muted != action.isMuted { await call.toggleMuted() }
            action.fulfill()
        }
    }
}

/// VoIP push (PushKit): calls ring when the app is closed. The token goes
/// to Hearth (Talk.register_push) after each sign-in and whenever it
/// changes; a push is read by the core (call_push) and reported to CallKit
/// at once, as iOS requires of every VoIP push.
@MainActor
final class VoipPush: NSObject, PKPushRegistryDelegate {
    private let registry = PKPushRegistry(queue: .main)
    private let app: TalkAppModel
    private let calls: CallCenter

    init(app: TalkAppModel, calls: CallCenter) {
        self.app = app
        self.calls = calls
        super.init()
        registry.delegate = self
        registry.desiredPushTypes = [.voIP]
    }

    /// APNs' environment of this build (Info.plist, HearthApnsEnvironment:
    /// "development" for Debug, "production" otherwise).
    static var environment: String {
        Bundle.main.object(forInfoDictionaryKey: "HearthApnsEnvironment") as? String ?? ""
    }

    /// A call push's payload (JSON): rings, or stops the ringing. Every
    /// push is reported to CallKit, even one that only ends a call this
    /// device never rang.
    func handle(payload: String) {
        guard let call = CoreTalk.pushedCall(payload: payload) else {
            calls.reportEnded()
            return
        }
        if call.state != .ring && !calls.ringing(callId: call.callId) && !calls.reportHeld(callId: call.callId) {
            calls.reportEnded()
        }
        // Every push is reported, including repeats and a second ring
        // while the first one owns the single system call slot.
        if call.state == .ring && calls.busy {
            if !calls.reportHeld(callId: call.callId) { calls.reportEnded() }
            return
        }
        app.pushed(call)
    }

    nonisolated func pushRegistry(_ registry: PKPushRegistry, didUpdate credentials: PKPushCredentials, for type: PKPushType) {
        let hex = credentials.token.map { String(format: "%02x", $0) }.joined()
        MainActor.assumeIsolated {
            Task { await app.received(pushToken: hex, environment: Self.environment) }
        }
    }

    nonisolated func pushRegistry(_ registry: PKPushRegistry, didReceiveIncomingPushWith payload: PKPushPayload,
                                  for type: PKPushType, completion: @escaping () -> Void) {
        let json = (try? JSONSerialization.data(withJSONObject: payload.dictionaryPayload)).map { String(decoding: $0, as: UTF8.self) } ?? "{}"
        MainActor.assumeIsolated { handle(payload: json) }
        completion()
    }
}

/// A test build's sample call: the mockups' video stills stand for both
/// sides, the other side "joins" at once. A group's call has five others
/// (two pages of the grid), the last of them speaking, so the grid brings
/// them onto the first page. A sample split call (``breakout``) hears
/// Hearth's word, moves and gets the room's board and a broadcast.
@MainActor
@Observable
final class SampleMedia: CallMedia, CallStage {
    @ObservationIgnored var changed: (@MainActor (CallMediaChange) -> Void)?
    @ObservationIgnored var received: (@MainActor (String, [UInt8], Bool) -> Void)?
    private var camera = false
    private let sample: (String) -> URL?
    private let group: @MainActor (Int64) -> Bool
    @ObservationIgnored private var bytes: UInt64 = 0
    /// A sample split call: Hearth's word that the plan changed comes
    /// after joining, and the breakout room's board and a host's broadcast
    /// after the move, in the web's packets.
    private let breakout: Bool

    init(sample: @escaping (String) -> URL?, breakout: Bool = false, group: @escaping @MainActor (Int64) -> Bool = { _ in false }) {
        self.sample = sample
        self.group = group
        self.breakout = breakout
    }

    var remoteVideo: AnyView? { sample("video_ada").map { AnyView(FileImage(url: $0, fill: true)) } }
    var localVideo: AnyView? { camera ? sample("video_me").map { AnyView(FileImage(url: $0, fill: true)) } : nil }
    func video(for id: String) -> AnyView? { remoteVideo }

    func connect(_ join: CallTicket, microphone: Bool, camera: Bool) async throws {
        self.camera = camera
        // The other side answers at once, or after the test's wait
        // (HEARTH_TEST_ANSWER_AFTER: the caller's Calling and ringback).
        let wait = Samples.answerAfter
        if wait > 0 {
            Task { @MainActor [weak self] in
                try? await Task.sleep(for: .seconds(wait))
                self?.changed?(.remote(present: true, video: true))
            }
        } else {
            changed?(.remote(present: true, video: true))
        }
        if group(join.roomId) {
            changed?(.people([
                CallPerson(id: "s1", name: "Mum", video: camera, lastSpokeAt: Date(timeIntervalSince1970: 1)),
                CallPerson(id: "s2", name: "Chidi Obi", video: false),
                CallPerson(id: "s3", name: "Bisi Lawal", video: camera),
                CallPerson(id: "s4", name: "Sam Adeyemi", video: false),
                CallPerson(id: "s5", name: "Tolu Bello", video: false, speaking: true, lastSpokeAt: Date(timeIntervalSince1970: 2)),
            ]))
        }
        if breakout { deliver(CallTopic.breakouts, #"{"v":1}"#, fromSomeone: false) }
    }

    /// Media always arriving: a sample call never says Reconnecting.
    func receivedBytes() async -> UInt64? {
        bytes += 1
        return bytes
    }

    func move(url: String, token: String) async throws {
        guard breakout, url.hasSuffix("-r\(Samples.breakoutRoom)") else { return }
        deliver(CallTopic.board, Self.board, fromSomeone: true)
        deliver(CallTopic.say, #"{"text":"Five minutes left","at":1}"#, fromSomeone: false)
    }
    func send(_ data: [UInt8], topic: String) async {}

    /// A packet from the room, a moment later (as the network would).
    private func deliver(_ topic: String, _ json: String, fromSomeone: Bool) {
        Task { @MainActor [weak self] in
            try? await Task.sleep(for: .milliseconds(300))
            self?.received?(topic, Array(json.utf8), fromSomeone)
        }
    }

    /// A breakout room's board as the web sends it: a box, a pen stroke
    /// and a word.
    private static let board = #"""
    {"t":"e","els":[
    {"id":"b1","type":"rectangle","version":2,"versionNonce":11,"index":"a0","x":40,"y":40,"width":260,"height":150,"angle":0,"strokeColor":"#1971c2","backgroundColor":"#a5d8ff","strokeWidth":2},
    {"id":"b2","type":"freedraw","version":5,"versionNonce":12,"index":"a1","x":60,"y":240,"width":220,"height":60,"angle":0,"strokeColor":"#e03131","backgroundColor":"transparent","strokeWidth":2,"points":[[0,30],[40,0],[80,50],[120,10],[160,60],[220,20]]},
    {"id":"b3","type":"text","version":1,"versionNonce":13,"index":"a2","x":70,"y":95,"width":200,"height":36,"angle":0,"strokeColor":"#1e1e1e","backgroundColor":"transparent","strokeWidth":1,"text":"Ideas","fontSize":28}
    ]}
    """#
    func stopConnecting() {}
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

/// What CallKit last answered when a call was reported: the system's
/// incoming-call screen cannot be read by every test (the simulator), so
/// test builds show this to the UI tests (TalkRootView) and the log keeps
/// it in every build.
@MainActor
@Observable
final class CallKitOutcome {
    static let shared = CallKitOutcome()
    var last: String?
}
