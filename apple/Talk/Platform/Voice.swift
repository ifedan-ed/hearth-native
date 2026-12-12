// Voice notes: recording one (AAC in audio/mp4, as Hearth's voice notes
// are sent from the apps) with its waveform, and playing one back.

import AVFoundation
import Observation

/// Plays one voice note, with its progress for the waveform.
@MainActor
@Observable
final class VoicePlayer {
    private(set) var playing = false
    /// 0 to 1.
    private(set) var progress: Double = 0
    @ObservationIgnored private var player: AVAudioPlayer?
    @ObservationIgnored private var ticker: Task<Void, Never>?

    func play(_ url: URL) {
        do {
            try AVAudioSession.sharedInstance().setCategory(.playback, mode: .spokenAudio)
            try AVAudioSession.sharedInstance().setActive(true)
            if player?.url != url { player = try AVAudioPlayer(contentsOf: url) }
            player?.play()
            playing = true
            tick()
        } catch {
            // A note the system cannot read (the web's voice notes in
            // WebM): nothing plays, the button stays as it was.
            playing = false
        }
    }

    func pause() {
        player?.pause()
        playing = false
        ticker?.cancel()
    }

    /// Follows the playback a few times a second until it ends.
    private func tick() {
        ticker?.cancel()
        ticker = Task { [weak self] in
            while let self, let player = self.player, !Task.isCancelled {
                self.progress = player.duration > 0 ? player.currentTime / player.duration : 0
                if !player.isPlaying {
                    self.playing = false
                    if self.progress > 0.98 || player.currentTime == 0 { self.progress = 0 }
                    return
                }
                try? await Task.sleep(for: .milliseconds(50))
            }
        }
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
            try AVAudioSession.sharedInstance().setCategory(.playAndRecord, mode: .default, options: [.defaultToSpeaker])
            try AVAudioSession.sharedInstance().setActive(true)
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
