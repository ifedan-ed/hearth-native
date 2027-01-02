// Calls through the system: CallKit shows them as the phone's own calls
// (the lock screen, the Phone app's recents, the Dynamic Island), and
// PushKit's VoIP push will ring the phone when the app is closed. The
// media is LiveKit's (LiveKitMedia); a test build's sample calls use
// SampleMedia and leave CallKit out.

import AVFoundation
import CallKit
import class HearthCore.CallBoard
import struct HearthCore.BoardPoint
import Observation
import PushKit
import SwiftUI
import TalkKit
import os

/// Starts and ends calls for the views, and is CallKit's side of the desk:
/// CallDesk (TalkKit) decides what each call, push and action means, this
/// hands it on to CXProvider and back.
@MainActor
final class CallCenter: NSObject {
    /// The current call's video, for the call screen.
    private(set) var stage: (any CallStage)?
    private var desk: CallDesk?
    /// CallKit's provider and the call's sound; nil in a test build's
    /// sample calls.
    private let provider: CXProvider?
    private let sound: CallSound?
    private let controller = CXCallController()
    /// Who each call started here is with, until it is over.
    private var names: [UUID: String] = [:]
    nonisolated private static let log = Logger(subsystem: "com.danvics.hearth.talk", category: "calls")

    init(app: TalkAppModel, useCallKit: Bool, makeMedia: @escaping @MainActor (CallSound?) -> any CallMedia & CallStage) {
        if useCallKit {
            let config = CXProviderConfiguration()
            config.supportsVideo = true
            config.maximumCallGroups = 1
            config.maximumCallsPerCallGroup = 1
            config.supportedHandleTypes = [.generic]
            config.includesCallsInRecents = true
            provider = CXProvider(configuration: config)
            sound = CallSound(engine: CallAudio.shared)
        } else {
            provider = nil
            sound = nil
        }
        super.init()
        sound?.onActive = {
            Ringback.shared.audio(active: $0)
            VoiceSession.inCall = $0
        }
        desk = CallDesk(app: app, system: useCallKit ? self : nil, sound: sound) { [weak self, sound] in
            let m = makeMedia(sound)
            self?.stage = m
            return m
        }
        desk?.onMissed = { ChatPushes.missed(room: $0, name: $1) }
        provider?.setDelegate(self, queue: nil)
    }

    /// Asked for once, before anyone can call: a first call answered on the
    /// lock screen could not ask, and would be heard and not spoken in.
    func askForMicrophone() async {
        guard provider != nil else { return }
        _ = await CallPermission.ask(.microphone)
    }

    /// A call back from the phone's Recents, which knows the chat by the
    /// handle the call was shown with. Calls of versions before had only
    /// the name.
    func callBack(_ handle: String, video: Bool, app: TalkAppModel) {
        let rooms = (try? app.talk?.rooms()) ?? []
        guard let room = rooms.first(where: { Self.handle($0.id) == handle }) ?? rooms.first(where: { $0.name == handle }) else { return }
        start(roomId: room.id, title: room.name, video: video)
    }

    private static func handle(_ room: Int64) -> String { "talk:\(room)" }

    /// A call started from a chat's video or call button, or with
    /// `joining` one that is going on there. The system's questions come
    /// first, while nobody's phone rings; a no starts the call without.
    func start(roomId: Int64, title: String, video: Bool, joining: Int64? = nil) {
        guard let desk, !desk.busy else { return }
        guard provider != nil else {
            desk.start(roomId: roomId, title: title, video: video, joining: joining)
            return
        }
        Task {
            _ = await CallPermission.ask(.microphone)
            if video { _ = await CallPermission.ask(.camera) }
            desk.start(roomId: roomId, title: title, video: video, joining: joining)
        }
    }

    func end() { desk?.end() }
    func retry(_ call: CallModel) { desk?.retry(call) }
    func retrySound() { desk?.retrySound() }
    func resume() { desk?.resume() }
    func pushed(_ push: PushedCall?) { desk?.pushed(push) }
}

extension CallCenter: SystemCalls {
    func incoming(_ id: UUID, room: Int64, name: String, video: Bool, refused: @escaping @MainActor (String?) -> Void) {
        let update = CXCallUpdate()
        update.remoteHandle = CXHandle(type: .generic, value: room > 0 ? Self.handle(room) : name)
        update.localizedCallerName = name
        update.hasVideo = video
        provider?.reportNewIncomingCall(with: id, update: update) { error in
            let why = error.map { String(describing: $0) }
            Self.log.notice("CallKit incoming call \(id, privacy: .public): \(why ?? "ringing", privacy: .public)")
            Task { @MainActor in
                CallKitOutcome.shared.last = why.map { "refused: \($0)" } ?? "ringing \(name)"
                refused(why)
            }
        }
    }

    func start(_ id: UUID, room: Int64, name: String, video: Bool, refused: @escaping @MainActor (String) -> Void) {
        let action = CXStartCallAction(call: id, handle: CXHandle(type: .generic, value: Self.handle(room)))
        action.isVideo = video
        request(action, refused)
        names[id] = name
    }

    func resume(_ id: UUID) {
        request(CXSetHeldCallAction(call: id, onHold: false)) { _ in }
    }

    func end(_ id: UUID, refused: @escaping @MainActor (String) -> Void) {
        request(CXEndCallAction(call: id), refused)
    }

    private func request(_ action: CXAction, _ refused: @escaping @MainActor (String) -> Void) {
        let what = String(describing: type(of: action))
        controller.request(CXTransaction(action: action)) { error in
            let why = error.map { String(describing: $0) }
            Self.log.notice("CallKit asked for \(what, privacy: .public): \(why ?? "yes", privacy: .public)")
            if let why { Task { @MainActor in refused(why) } }
        }
    }

    func connecting(_ id: UUID) {
        named(id)
        provider?.reportOutgoingCall(with: id, startedConnectingAt: Date())
    }
    func connected(_ id: UUID) {
        provider?.reportOutgoingCall(with: id, connectedAt: Date())
        named(id)
    }

    /// The name the system shows for a call started here (its screen,
    /// Recents), beside the handle the chat is known by. Told as it starts
    /// and again once it is on: the start's own action carries only the
    /// handle, and the system may take that for the name.
    private func named(_ id: UUID) {
        guard let name = names[id] else { return }
        let update = CXCallUpdate()
        update.localizedCallerName = name
        provider?.reportCall(with: id, updated: update)
    }

    func ended(_ id: UUID, _ why: CallEnd) {
        Self.log.notice("CallKit told call \(id, privacy: .public) is over: \(String(describing: why), privacy: .public)")
        let reason: CXCallEndedReason = switch why {
        case .remote: .remoteEnded
        case .elsewhere: .answeredElsewhere
        case .unanswered: .unanswered
        case .failed: .failed
        }
        provider?.reportCall(with: id, endedAt: Date(), reason: reason)
        names[id] = nil
    }
}

// CallKit calls these on the main queue (setDelegate's queue is nil), in
// the order things happen; each is taken there and then, so an action is
// never handled after a push that came behind it. The actions are not
// Sendable: each is handed on as is (nonisolated(unsafe)) to be fulfilled.
extension CallCenter: CXProviderDelegate {
    nonisolated func provider(_ provider: CXProvider, timedOutPerforming action: CXAction) {
        Self.log.notice("CallKit timed out: \(String(describing: type(of: action)), privacy: .public)")
    }

    nonisolated func providerDidReset(_ provider: CXProvider) {
        Self.log.notice("CallKit reset: the call hung up")
        MainActor.assumeIsolated { desk?.reset() }
    }

    nonisolated func provider(_ provider: CXProvider, perform action: CXStartCallAction) {
        nonisolated(unsafe) let action = action
        MainActor.assumeIsolated { begin(action, desk?.performStart(action.callUUID) == true) }
    }

    nonisolated func provider(_ provider: CXProvider, perform action: CXAnswerCallAction) {
        nonisolated(unsafe) let action = action
        MainActor.assumeIsolated { begin(action, desk?.performAnswer(action.callUUID) == true) }
    }

    /// Fulfilled as soon as the session is set up, never after the call has
    /// joined: CallKit activates the session (didActivate) only then.
    private func begin(_ action: CXCallAction, _ taken: Bool) {
        nonisolated(unsafe) let action = action
        guard taken else { action.fail(); return }
        Task {
            await sound?.ready()
            action.fulfill()
        }
    }

    nonisolated func provider(_ provider: CXProvider, perform action: CXEndCallAction) {
        // Logged: a call ending by the system's word is told from one
        // ending by the app's.
        Self.log.notice("CallKit end action \(action.callUUID, privacy: .public)")
        nonisolated(unsafe) let action = action
        Task { @MainActor in
            names[action.callUUID] = nil
            if await desk?.performEnd(action.callUUID) == true { action.fulfill() } else { action.fail() }
        }
    }

    nonisolated func provider(_ provider: CXProvider, perform action: CXSetMutedCallAction) {
        nonisolated(unsafe) let action = action
        Task { @MainActor in
            if await desk?.performMute(action.callUUID, action.isMuted) == true { action.fulfill() } else { action.fail() }
        }
    }

    nonisolated func provider(_ provider: CXProvider, perform action: CXSetHeldCallAction) {
        Self.log.notice("CallKit hold \(action.isOnHold, privacy: .public)")
        nonisolated(unsafe) let action = action
        Task { @MainActor in
            if await desk?.performHold(action.callUUID, action.isOnHold) == true { action.fulfill() } else { action.fail() }
        }
    }

    // The call's audio session: its sound runs only between these two.
    nonisolated func provider(_ provider: CXProvider, didActivate audioSession: AVAudioSession) {
        Self.log.notice("CallKit activated the audio session")
        MainActor.assumeIsolated { sound?.activated() }
    }

    nonisolated func provider(_ provider: CXProvider, didDeactivate audioSession: AVAudioSession) {
        Self.log.notice("CallKit deactivated the audio session")
        MainActor.assumeIsolated { sound?.deactivated() }
    }
}

/// VoIP push (PushKit): calls ring when the app is closed. The token goes
/// to Hearth (Talk.register_push) after each sign-in and whenever it
/// changes; a push is read by the core (call_push) and reported to CallKit
/// at once, as iOS requires of every VoIP push (CallDesk.pushed).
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

    /// A call push's payload (JSON). Another account's call is reported and
    /// ended at once, as any push that is no call of this phone's.
    func handle(payload: String) {
        calls.pushed(CoreTalk.pushedCall(payload: payload, me: PushAccount.signedIn))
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
    @ObservationIgnored var received: (@MainActor (String, [UInt8], String?) -> Void)?
    private var camera = false
    let effects = true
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
        switch Samples.trouble {
        case "failed": throw URLError(.cannotConnectToHost)
        case "microphone": changed?(.notAllowed(.microphone))
        case "camera": changed?(.notAllowed(.camera))
        case "sound": changed?(.microphoneFailed)
        default: break
        }
        if !Samples.manualAnswer { answer() }
        if group(join.roomId) {
            changed?(.people([
                CallPerson(id: "s1", name: "Mum", video: camera, lastSpokeAt: Date(timeIntervalSince1970: 1)),
                CallPerson(id: "s2", name: "Chidi Obi", video: false),
                CallPerson(id: "s3", name: "Bisi Lawal", video: camera),
                CallPerson(id: "s4", name: "Sam Adeyemi", video: false),
                CallPerson(id: "s5", name: "Tolu Bello", video: false, speaking: true, lastSpokeAt: Date(timeIntervalSince1970: 2)),
            ]))
        }
        if breakout { deliver(CallTopic.breakouts, #"{"v":1}"#, from: nil) }
    }

    func answer() {
        changed?(.remote(present: true, video: true))
    }

    /// Media always arriving: a sample call never says Reconnecting.
    func receivedBytes() async -> UInt64? {
        bytes += 1
        return bytes
    }

    func move(url: String, token: String) async throws {
        guard breakout, url.hasSuffix("-r\(Samples.breakoutRoom)") else { return }
        deliver(CallTopic.board, Self.board, from: "ada")
        deliver(CallTopic.say, #"{"text":"Five minutes left","at":1}"#, from: nil)
    }
    /// The other side has a whiteboard of its own: it takes what the person
    /// draws (the UI test reads how many shapes it holds), and adds a circle
    /// when they open the board.
    private let otherBoard = CallBoard()
    private(set) var otherShapes = 0
    func send(_ data: [UInt8], topic: String, to: String?) async {
        guard topic == CallTopic.board else { return }
        let had = otherBoard.scene().shown
        _ = otherBoard.take(data: Data(data))
        if !had && otherBoard.scene().shown {
            otherBoard.begin(kind: "ellipse", colour: "#1971c2", at: BoardPoint(x: 200, y: 60))
            _ = otherBoard.extend(through: [BoardPoint(x: 300, y: 130)])
            otherBoard.finish()
            for p in otherBoard.outgoing() { received?(CallTopic.board, [UInt8](p), "ada") }
        }
        otherShapes = otherBoard.scene().shapes.count
    }
    func isFirst(besides asker: String) -> Bool { true }

    /// A packet from the room, a moment later (as the network would).
    private func deliver(_ topic: String, _ json: String, from: String?) {
        Task { @MainActor [weak self] in
            try? await Task.sleep(for: .milliseconds(300))
            self?.received?(topic, Array(json.utf8), from)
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
    /// Shared at once: a simulator has no broadcast.
    func shareScreen() { changed?(.sharing(true)) }
    func stopSharing() { changed?(.sharing(false)) }
    func access(_ device: CallDevice) -> CallAccess { Samples.trouble == nil ? .allowed : .refused }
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
