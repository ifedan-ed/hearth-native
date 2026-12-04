// Read aloud's voice on iPhone and iPad: AVSpeechSynthesizer speaking the
// core's pieces (SpeechEngine), in the background too (the audio session's
// playback category for spoken audio; UIBackgroundModes audio in
// Info.plist), with the lock screen's Now Playing (title, author, cover)
// and its controls: play, pause, the toggle of headphones, and next and
// previous track as next and previous sentence.

#if os(iOS)
import AVFoundation
import HearthCore
import HearthKit
import MediaPlayer
import UIKit

/// The system's voice for read aloud.
@MainActor
final class SystemSpeech: NSObject, SpeechEngine, AVSpeechSynthesizerDelegate {
    var finished: (@MainActor () -> Void)?
    private let synthesizer = AVSpeechSynthesizer()
    /// The utterance last given: an end reported for another (one replaced
    /// by a skip) is not this piece's end.
    private var current: ObjectIdentifier?

    override init() {
        super.init()
        synthesizer.delegate = self
    }

    func speak(_ text: String, language: String, settings: SpeechSettings) {
        activateSession()
        let u = AVSpeechUtterance(string: text)
        u.voice = Self.voice(settings.voice, language: language)
        u.rate = SpeechRate.rate(speed: settings.speed, minimum: AVSpeechUtteranceMinimumSpeechRate,
                                 normal: AVSpeechUtteranceDefaultSpeechRate, maximum: AVSpeechUtteranceMaximumSpeechRate)
        current = ObjectIdentifier(u)
        if synthesizer.isSpeaking { synthesizer.stopSpeaking(at: .immediate) }
        synthesizer.speak(u)
    }

    func pause() { synthesizer.pauseSpeaking(at: .word) }
    func resume() { synthesizer.continueSpeaking() }

    func stop() {
        current = nil
        synthesizer.stopSpeaking(at: .immediate)
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
    }

    /// The voice's delegate is called on a thread of its choosing: the
    /// end is handed to the main actor.
    nonisolated func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didFinish utterance: AVSpeechUtterance) {
        let ended = ObjectIdentifier(utterance)
        Task { @MainActor in
            guard ended == self.current else { return }
            self.finished?()
        }
    }

    /// The chosen voice by its identifier; none chosen (or gone from the
    /// device): the system's voice for the book's language, then the
    /// system's own.
    static func voice(_ identifier: String, language: String) -> AVSpeechSynthesisVoice? {
        if !identifier.isEmpty, let v = AVSpeechSynthesisVoice(identifier: identifier) { return v }
        return language.isEmpty ? nil : AVSpeechSynthesisVoice(language: language)
    }

    /// Playback of spoken audio, not mixed with others: it goes on with
    /// the screen locked, and only an unmixed session is the lock
    /// screen's Now Playing.
    private func activateSession() {
        let s = AVAudioSession.sharedInstance()
        try? s.setCategory(.playback, mode: .spokenAudio)
        try? s.setActive(true)
    }
}

/// The lock screen's Now Playing and remote controls for a run of read
/// aloud, while it lives.
@MainActor
final class AloudNowPlaying {
    private let aloud: AloudController
    private var targets: [(MPRemoteCommand, Any)] = []

    init(aloud: AloudController) {
        self.aloud = aloud
        let c = MPRemoteCommandCenter.shared()
        add(c.playCommand) { $0.aloud.resume() }
        add(c.pauseCommand) { $0.aloud.pause() }
        add(c.togglePlayPauseCommand) { $0.aloud.toggle() }
        add(c.nextTrackCommand) { me in Task { await me.aloud.next() } }
        add(c.previousTrackCommand) { me in Task { await me.aloud.previous() } }
    }

    /// The book's title, author and cover on the lock screen.
    func show(title: String, author: String, cover: UIImage?) {
        var info: [String: Any] = [
            MPMediaItemPropertyTitle: title,
            MPMediaItemPropertyArtist: author,
            MPNowPlayingInfoPropertyMediaType: MPNowPlayingInfoMediaType.audio.rawValue,
            MPNowPlayingInfoPropertyPlaybackRate: 1.0,
        ]
        if let cover {
            info[MPMediaItemPropertyArtwork] = Self.artwork(cover)
        }
        MPNowPlayingInfoCenter.default().nowPlayingInfo = info
    }

    /// Playing or paused, for the lock screen's button (iOS reads it from
    /// the playback rate).
    func playing(_ on: Bool) {
        let center = MPNowPlayingInfoCenter.default()
        guard var info = center.nowPlayingInfo else { return }
        info[MPNowPlayingInfoPropertyPlaybackRate] = on ? 1.0 : 0.0
        center.nowPlayingInfo = info
    }

    /// The run ended: the controls and Now Playing go.
    func end() {
        for (command, target) in targets { command.removeTarget(target) }
        targets = []
        MPNowPlayingInfoCenter.default().nowPlayingInfo = nil
    }

    /// MediaPlayer asks for the picture on its own queue, so the closure
    /// is made outside the main actor: one made in here would carry the
    /// main actor's isolation, and Swift's check stops the app when it
    /// runs elsewhere (the crash on the first Read Aloud).
    private nonisolated static func artwork(_ cover: UIImage) -> MPMediaItemArtwork {
        MPMediaItemArtwork(boundsSize: cover.size) { _ in cover }
    }

    private func add(_ command: MPRemoteCommand, _ action: @escaping @MainActor (AloudNowPlaying) -> Void) {
        command.isEnabled = true
        let target = command.addTarget(handler: Self.handler { [weak self] in
            guard let self else { return }
            action(self)
        })
        targets.append((command, target))
    }

    /// The remote command's handler, made outside the main actor for the
    /// same reason as the artwork: it only hops to the main actor.
    private nonisolated static func handler(
        _ run: @escaping @MainActor @Sendable () -> Void
    ) -> (MPRemoteCommandEvent) -> MPRemoteCommandHandlerStatus {
        { _ in
            Task { @MainActor in run() }
            return .success
        }
    }
}
#endif
