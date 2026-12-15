// The caller's ringback tone: heard while the other side's phone rings,
// stopped when they answer, decline, the call ends or it rings out
// (CallModel.ringing says when). Played in CallKit's audio session once
// the system has activated it (provider(_:didActivate:)); a test build's
// sample calls, which have no CallKit, play at once. The tone is
// Talk/Sounds/ringback.wav, made by tools/talk/ringback.py.

import AVFoundation
import Observation

@MainActor
@Observable
final class Ringback {
    static let shared = Ringback()

    /// The tone is playing (the UI tests read it in test builds).
    private(set) var playing = false
    /// The call wants the tone.
    @ObservationIgnored private var ringing = false
    /// CallKit's audio session is active (true where there is no CallKit).
    @ObservationIgnored private var audioReady = false
    @ObservationIgnored private var player: AVAudioPlayer?

    /// Sample calls have no CallKit: the session counts as ready.
    func noCallKit() {
        audioReady = true
    }

    func set(ringing: Bool) {
        self.ringing = ringing
        update()
    }

    /// CallKit activated (or deactivated) the call's audio session.
    func audio(active: Bool) {
        audioReady = active
        update()
    }

    private func update() {
        let want = ringing && audioReady
        guard want != playing else { return }
        if want {
            guard let url = Bundle.main.url(forResource: "ringback", withExtension: "wav"),
                  let p = try? AVAudioPlayer(contentsOf: url) else { return }
            p.numberOfLoops = -1
            p.volume = 0.6
            p.play()
            player = p
        } else {
            player?.stop()
            player = nil
        }
        playing = want
    }
}
