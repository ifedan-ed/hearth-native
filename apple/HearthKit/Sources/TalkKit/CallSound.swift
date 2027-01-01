// When a call's sound may run. The system owns the audio session of a call
// it shows: the app says which kind of session it wants as the call is
// answered or started, fulfils the action, and may start the sound only
// once the system activated the session (CXProviderDelegate's didActivate).
// LiveKit left to itself activates the session as the microphone is
// published, which is before that. iOS refuses it while the call still
// rings, and every call answered on an iPhone ended there. So LiveKit's
// audio engine is held off until the system's word, as LiveKit asks of an
// app with CallKit; what was published meanwhile starts then.
//
// The rules are here, apart from LiveKit (CallAudio in the app), so the
// tests run on Linux.

import Foundation

/// The sound itself: LiveKit's engine and the phone's audio session.
public protocol SoundEngine: Sendable {
    /// Takes the session from LiveKit's own handling, with the engine off,
    /// and says what kind of session the call wants.
    func hold(speaker: Bool) async throws
    /// Runs the engine in the active session.
    func run(speaker: Bool) async throws
    func stop() async throws
    /// Moves a running call to or from the loudspeaker.
    func route(speaker: Bool) async throws
    /// Activates the session without the system.
    func activate() async throws
}

@MainActor
public final class CallSound {
    private let engine: any SoundEngine
    /// The system's word on the session.
    private var active = false
    /// A call wants sound.
    private var wanted = false
    private var running = false
    private var speaker = false
    /// Which call this is, so a wait begun for one never acts on another.
    private var turn = 0
    /// The steps one after another: LiveKit's engine is one for the app.
    private var steps: Task<Void, Never>?

    /// The call has no sound (true), or has it again.
    public var onProblem: @MainActor (Bool) -> Void = { _ in }
    /// Told when the system activates or deactivates the session.
    public var onActive: @MainActor (Bool) -> Void = { _ in }
    /// How long after a failure the engine is tried once more.
    public var again: Duration = .milliseconds(400)
    /// How long the system may take to activate the session of a call that
    /// is on, before the app does it itself.
    public var patience: Duration = .seconds(4)

    public init(engine: any SoundEngine) {
        self.engine = engine
    }

    /// A call was answered or started.
    public func begin(speaker: Bool) {
        turn += 1
        wanted = true
        self.speaker = speaker
        // The engine may still run for the call before: held off again,
        // unless the session is active for this one already.
        step { sound in
            if sound.active, sound.running {
                try? await sound.engine.route(speaker: speaker)
                return
            }
            sound.running = false
            // A session that cannot be set up yet is set up as it runs.
            try? await sound.engine.hold(speaker: speaker)
        }
        settle()
    }

    /// LiveKit may join and publish: the engine is held off (or the
    /// session is active).
    public func ready() async {
        await steps?.value
    }

    /// The call is in its room. The system's activation is waited for this
    /// long and no longer: a call never stays silent for the want of it.
    public func joined() {
        let mine = turn
        Task { [patience] in
            try? await Task.sleep(for: patience)
            guard mine == turn, wanted, !active else { return }
            retry()
        }
    }

    /// The system activated the call's audio session.
    public func activated() {
        active = true
        onActive(true)
        settle()
    }

    public func deactivated() {
        active = false
        onActive(false)
        settle()
    }

    public func end() {
        turn += 1
        wanted = false
        settle()
    }

    public func setSpeaker(_ on: Bool) {
        guard wanted, speaker != on else { return }
        speaker = on
        step { sound in
            guard sound.running else { return }
            try? await sound.engine.route(speaker: sound.speaker)
        }
    }

    /// Try again, or the microphone was just allowed: the engine starts
    /// anew, in a session the app activates itself if the system has not.
    public func retry() {
        step { sound in
            guard sound.wanted else { return }
            if sound.running { try? await sound.engine.stop() }
            sound.running = false
            if !sound.active {
                do {
                    try await sound.engine.activate()
                    sound.active = true
                    sound.onActive(true)
                } catch {
                    sound.onProblem(true)
                }
            }
        }
        settle()
    }

    /// Brings the engine to where it should be.
    private func settle() {
        step { sound in
            guard sound.active && sound.wanted else {
                if sound.running {
                    sound.running = false
                    try? await sound.engine.stop()
                }
                return
            }
            guard !sound.running else { return }
            for attempt in 0..<2 {
                do {
                    try await sound.engine.run(speaker: sound.speaker)
                    sound.running = true
                    sound.onProblem(false)
                    return
                } catch where attempt == 0 {
                    try? await Task.sleep(for: sound.again)
                    guard sound.active, sound.wanted else { return }
                } catch {
                    sound.onProblem(true)
                }
            }
        }
    }

    private func step(_ work: @escaping @MainActor (CallSound) async -> Void) {
        let before = steps
        steps = Task {
            await before?.value
            await work(self)
        }
    }
}
