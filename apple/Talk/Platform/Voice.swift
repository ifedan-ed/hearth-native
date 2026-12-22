// Voice notes: recording one (AAC in audio/mp4, as Hearth's voice notes
// are sent from the apps) with its waveform, and playing a chat's notes
// one after another.

import AVFoundation
import Observation
import SwiftUI
import TalkKit

/// Plays a chat's voice notes, one at a time and one after another, as
/// WhatsApp does: when a note ends, the next message below it plays if it
/// is a voice note too (ChatModel.nextVoice: never past a message of
/// another kind, whoever sent it), after a short tone. Each note is marked
/// played as it starts, and the chat keeps the one playing in view.
/// Pausing, or tapping another note, ends the run there.
@MainActor
@Observable
final class VoicePlayer: NSObject, AVAudioPlayerDelegate {
    /// The note playing (or paused at its place), and how far it is (0 to 1).
    private(set) var key: String?
    private(set) var playing = false
    private(set) var progress: Double = 0
    @ObservationIgnored private var player: AVAudioPlayer?
    @ObservationIgnored private var ticker: Task<Void, Never>?
    @ObservationIgnored private var chat: ChatModel?
    @ObservationIgnored private var current: ChatMessage?
    @ObservationIgnored private var app: TalkAppModel?
    /// The short tone between two notes of a run.
    @ObservationIgnored private var tone: AVAudioPlayer?

    /// Plays `message` (or pauses it, when it is the one playing); a run
    /// follows on from it.
    func toggle(_ message: ChatMessage, in chat: ChatModel, app: TalkAppModel) async {
        if key == message.key, playing {
            pause()
            return
        }
        self.chat = chat
        self.app = app
        if key == message.key, let player {
            try? VoiceSession.take(.playback, mode: .spokenAudio)
            player.play()
            playing = true
            chat.voiceStarted(message)
            tick()
            return
        }
        await start(message)
    }

    /// Pauses: the run ends here.
    func pause() {
        player?.pause()
        if playing { VoiceSession.release() }
        playing = false
        ticker?.cancel()
        chat?.voiceStopped()
    }

    private func start(_ message: ChatMessage) async {
        guard let chat, let app, let url = try? await app.talk?.attachment(roomId: chat.roomId, key: message.key) else { return }
        do {
            try VoiceSession.take(.playback, mode: .spokenAudio)
            let p = try AVAudioPlayer(contentsOf: url)
            p.delegate = self
            player?.stop()
            player = p
            key = message.key
            current = message
            progress = 0
            p.play()
            playing = true
            chat.voiceStarted(message)
            tick()
        } catch {
            // A note the system cannot read: nothing plays, the run ends.
            playing = false
            chat.voiceStopped()
        }
    }

    nonisolated func audioPlayerDidFinishPlaying(_ p: AVAudioPlayer, successfully flag: Bool) {
        Task { @MainActor in await self.finished() }
    }

    /// A note ended: the next of the run after the tone, else the end.
    private func finished() async {
        playing = false
        progress = 0
        ticker?.cancel()
        guard let chat, let current, let next = chat.nextVoice(after: current) else {
            key = nil
            chat?.voiceStopped()
            VoiceSession.release()
            return
        }
        await playTone()
        await start(next)
    }

    /// WhatsApp's short tone between two notes of a run.
    private func playTone() async {
        guard let url = Bundle.main.url(forResource: "voice-next", withExtension: "wav"),
              let t = try? AVAudioPlayer(contentsOf: url) else { return }
        tone = t
        t.volume = 0.5
        t.play()
        try? await Task.sleep(for: .milliseconds(Int(t.duration * 1000) + 80))
    }

    /// Follows the playback a few times a second.
    private func tick() {
        ticker?.cancel()
        ticker = Task { [weak self] in
            while let self, let player = self.player, !Task.isCancelled, player.isPlaying {
                self.progress = player.duration > 0 ? player.currentTime / player.duration : 0
                try? await Task.sleep(for: .milliseconds(50))
            }
        }
    }
}

extension EnvironmentValues {
    /// The chat's one voice player (ChatView makes it).
    @Entry var voicePlayer: VoicePlayer?
}

/// The phone's audio session for a voice note, played or recorded: taken
/// for its length and given back, so the music or podcast it stopped goes
/// on after. In a call the session is the call's and is left alone.
@MainActor
enum VoiceSession {
    static var inCall = false

    static func take(_ category: AVAudioSession.Category, mode: AVAudioSession.Mode, options: AVAudioSession.CategoryOptions = []) throws {
        guard !inCall else { return }
        try AVAudioSession.sharedInstance().setCategory(category, mode: mode, options: options)
        try AVAudioSession.sharedInstance().setActive(true)
    }

    /// Not given back while something still plays in it: iOS refuses, and
    /// that note's own end does it.
    static func release() {
        guard !inCall else { return }
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
    }
}

/// Records a voice note while the microphone is held: AAC, mono, into a
/// file the core then seals and sends; the level is sampled for the
/// waveform (48 bars, 0 to 255, as Hearth keeps them).
@MainActor
@Observable
final class VoiceRecorder {
    private(set) var recording = false
    /// Since the press, for the clock over the bar.
    private(set) var started: Date?
    /// Paused (the locked bar's pause): the clock and the levels stand.
    private(set) var paused = false
    /// The latest levels (0 to 1), for the live waveform of the locked bar.
    private(set) var recent: [Double] = []
    @ObservationIgnored private var recorder: AVAudioRecorder?
    @ObservationIgnored private var levels: [Float] = []
    @ObservationIgnored private var sampler: Task<Void, Never>?

    /// What a finished recording gives the chat.
    struct Note {
        let url: URL
        let durationMs: Int64
        let waveform: [UInt8]
    }

    /// Starts recording; false when the microphone is not allowed.
    func start() async -> Bool {
        guard await AVAudioApplication.requestRecordPermission() else { return false }
        let url = FileManager.default.temporaryDirectory.appending(path: "voice-\(UUID().uuidString).m4a")
        let settings: [String: Any] = [
            AVFormatIDKey: kAudioFormatMPEG4AAC, AVSampleRateKey: 44_100, AVNumberOfChannelsKey: 1,
            AVEncoderAudioQualityKey: AVAudioQuality.high.rawValue,
        ]
        do {
            try VoiceSession.take(.playAndRecord, mode: .default, options: [.defaultToSpeaker])
            let r = try AVAudioRecorder(url: url, settings: settings)
            r.isMeteringEnabled = true
            guard r.record() else { return false }
            recorder = r
            levels = []
            started = Date()
            recording = true
            sample()
            return true
        } catch {
            return false
        }
    }

    /// The length recorded so far (pauses left out).
    var elapsed: TimeInterval { recorder?.currentTime ?? 0 }

    /// Pauses or goes on (a locked recording).
    func togglePause() {
        guard let r = recorder else { return }
        if paused { r.record() } else { r.pause() }
        paused.toggle()
    }

    /// Stops; nil when it was too short to send (under half a second) or
    /// `discard` (the press slid away).
    func stop(discard: Bool = false) -> Note? {
        sampler?.cancel()
        guard let r = recorder else { return nil }
        let duration = r.currentTime
        r.stop()
        recorder = nil
        VoiceSession.release()
        recording = false
        paused = false
        recent = []
        started = nil
        guard !discard, duration >= 0.5 else {
            try? FileManager.default.removeItem(at: r.url)
            return nil
        }
        return Note(url: r.url, durationMs: Int64(duration * 1000), waveform: Self.bars(levels, count: 48))
    }

    private func sample() {
        sampler = Task { [weak self] in
            while let self, let r = self.recorder, !Task.isCancelled {
                r.updateMeters()
                guard !self.paused else {
                    try? await Task.sleep(for: .milliseconds(50))
                    continue
                }
                let level = r.averagePower(forChannel: 0)
                self.levels.append(level)
                self.recent = Array((self.recent + [Double(max(0, min(1, (level + 50) / 50)))]).suffix(40))
                try? await Task.sleep(for: .milliseconds(50))
            }
        }
    }

    /// The levels (dB, -160 to 0) folded into `count` bars of 0 to 255.
    static func bars(_ levels: [Float], count: Int) -> [UInt8] {
        guard !levels.isEmpty else { return Array(repeating: 0, count: count) }
        return (0..<count).map { i in
            let lo = i * levels.count / count, hi = max(lo + 1, (i + 1) * levels.count / count)
            let peak = levels[lo..<min(hi, levels.count)].max() ?? -160
            // -50 dB and below is silence; 0 dB the top.
            let v = max(0, min(1, (peak + 50) / 50))
            return UInt8((v * 255).rounded())
        }
    }
}
