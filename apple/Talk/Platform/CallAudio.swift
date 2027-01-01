// A call's sound on the phone, as CallSound directs it: LiveKit's audio
// engine and the audio session. LiveKit's README ("Integration with
// CallKit") asks for exactly this: its own handling of the session off,
// and its engine unavailable outside didActivate and didDeactivate. A
// microphone published while the engine is unavailable is joined to the
// call and starts with the engine.
//
// LiveKit waits on WebRTC's threads for these, so they run on a queue of
// their own, never on the main thread.

import AVFoundation
import LiveKit
import TalkKit
import UIKit
import os

final class CallAudio: SoundEngine {
    static let shared = CallAudio()
    private let queue = DispatchQueue(label: "com.danvics.hearth.talk.audio", qos: .userInitiated)
    private static let log = Logger(subsystem: "com.danvics.hearth.talk", category: "calls")

    /// A meeting is on (used on `queue` alone). Meetings are not the
    /// system's calls: LiveKit handles their session itself.
    nonisolated(unsafe) private var meeting = false
    /// The session was activated here and not by the system (on `queue`).
    nonisolated(unsafe) private var own = false

    func hold(speaker: Bool) async throws {
        try await on("hold") {
            AudioManager.shared.audioSession.isAutomaticConfigurationEnabled = false
            try AudioManager.shared.setEngineAvailability(.none)
            try Self.configure(speaker: speaker)
        }
    }

    func run(speaker: Bool) async throws {
        try await on("run") {
            try Self.configure(speaker: speaker)
            // Without the permission the engine would refuse to start at
            // all: the call is then heard, and only not spoken in.
            let microphone = AVAudioApplication.shared.recordPermission == .granted
            try AudioManager.shared.setEngineAvailability(AudioEngineAvailability(isInputAvailable: microphone, isOutputAvailable: true))
        }
    }

    func stop() async throws {
        try await on("stop") { [self] in
            if own {
                own = false
                try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
            }
            AudioManager.shared.audioSession.isAutomaticConfigurationEnabled = meeting
            try AudioManager.shared.setEngineAvailability(meeting ? .default : .none)
        }
    }

    func route(speaker: Bool) async throws {
        try await on("route") { try Self.configure(speaker: speaker) }
    }

    func activate() async throws {
        try await on("activate") { [self] in
            try AVAudioSession.sharedInstance().setActive(true)
            own = true
        }
    }

    /// A meeting begins or ends.
    func meeting(_ on: Bool) async {
        try? await self.on("meeting \(on)") { [self] in
            meeting = on
            guard on else { return }
            AudioManager.shared.audioSession.isAutomaticConfigurationEnabled = true
            try AudioManager.shared.setEngineAvailability(.default)
        }
    }

    /// The kind of session a call wants: LiveKit's own for a call held to
    /// the ear or on the loudspeaker.
    private static func configure(speaker: Bool) throws {
        let kind: AudioSessionConfiguration = speaker ? .playAndRecordSpeaker : .playAndRecordReceiver
        let session = AVAudioSession.sharedInstance()
        try session.setCategory(kind.category, mode: kind.mode, options: kind.categoryOptions)
        // WebRTC's own 20 ms, a hint LiveKit gives when it sets the session.
        try session.setPreferredIOBufferDuration(0.02)
    }

    private func on(_ what: String, _ work: @escaping @Sendable () throws -> Void) async throws {
        try await withCheckedThrowingContinuation { (done: CheckedContinuation<Void, any Error>) in
            queue.async {
                let result = Result { try work() }
                // What the phone's log needs to tell why a call was silent.
                switch result {
                case .success: Self.log.notice("call audio \(what, privacy: .public)")
                case .failure(let e): Self.log.error("call audio \(what, privacy: .public) failed: \(String(describing: e), privacy: .public)")
                }
                done.resume(with: result)
            }
        }
    }
}

/// The person's permission for the call's devices.
enum CallPermission {
    static func access(_ device: CallDevice) -> CallAccess {
        switch device {
        case .microphone:
            switch AVAudioApplication.shared.recordPermission {
            case .granted: .allowed
            case .undetermined: .unasked
            default: .refused
            }
        case .camera:
            switch AVCaptureDevice.authorizationStatus(for: .video) {
            case .authorized: .allowed
            case .notDetermined: .unasked
            default: .refused
            }
        }
    }

    /// Allowed, after the system's question where it can be put now. Behind
    /// the lock screen or another app iOS holds the question back, and the
    /// call would wait on it: that is a no for now, and the call asks once
    /// it is in front (CallModel.askAgain).
    @MainActor
    static func ask(_ device: CallDevice) async -> Bool {
        switch access(device) {
        case .allowed: return true
        case .refused: return false
        case .unasked:
            guard UIApplication.shared.applicationState == .active else { return false }
            switch device {
            case .microphone: return await AVAudioApplication.requestRecordPermission()
            case .camera: return await LiveKitSDK.ensureDeviceAccess(for: [.video])
            }
        }
    }
}
