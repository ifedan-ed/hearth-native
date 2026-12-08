// Read aloud under an answer (the web's aloud.tsx): the core cuts the
// answer into the pieces said (no code, no citation numbers; sentence
// ends), Hearth speaks each in the person's chosen voice (Settings >
// Copilot's Voice, or their Reader voice) as an audio file, and the
// platform's player plays it; the next piece is fetched while one plays,
// so the reading runs on without gaps. Pressed again, or another answer
// read, it stops.

import Foundation
import HearthCore
import Observation

/// The platform's player of an audio file (AVAudioPlayer on Apple
/// platforms). It tells when a file ends by itself.
@MainActor
public protocol AnswerPlayer: AnyObject {
    /// Called when the file last given has played to its end.
    var finished: (@MainActor () -> Void)? { get set }
    /// Plays `file` now, replacing anything playing.
    func play(_ file: URL) throws
    /// Stops playing.
    func stop()
}

@MainActor
@Observable
public final class CopilotAloud {
    /// The answer being read (its item's id), or nil.
    public private(set) var reading: String?

    @ObservationIgnored private let core: any CopilotProtocol
    @ObservationIgnored private let player: any AnswerPlayer
    /// Told a failure in Hearth's words.
    @ObservationIgnored private let failed: @MainActor (String) -> Void
    /// The pieces of the answer being read, the next to play, and each
    /// piece's file as it is fetched.
    @ObservationIgnored private var pieces: [String] = []
    @ObservationIgnored private var next = 0
    @ObservationIgnored private var fetched: [Int: Task<URL?, Never>] = [:]
    /// The reading's own number: a newer reading or a stop ends the older.
    @ObservationIgnored private var round = 0

    public init(core: any CopilotProtocol, player: any AnswerPlayer, failed: @escaping @MainActor (String) -> Void) {
        self.core = core
        self.player = player
        self.failed = failed
        player.finished = { [weak self] in self?.playNext() }
    }

    /// Reads answer `id` (its Markdown `text`), or stops it when it is the
    /// one being read.
    public func toggle(id: String, text: String) {
        if reading == id {
            stop()
            return
        }
        stop()
        pieces = copilotSpeechPieces(markdown: text)
        guard !pieces.isEmpty else { return }
        reading = id
        round += 1
        next = 0
        playNext()
    }

    /// Stops reading.
    public func stop() {
        round += 1
        player.stop()
        fetched.values.forEach { $0.cancel() }
        fetched = [:]
        reading = nil
    }

    /// The piece at `i`'s file, fetched once.
    private func fetch(_ i: Int) -> Task<URL?, Never>? {
        guard i < pieces.count else { return nil }
        if let t = fetched[i] { return t }
        let text = pieces[i]
        let t = Task { [core] () -> URL? in
            guard let p = try? await core.speech(text: text) else { return nil }
            return URL(fileURLWithPath: p)
        }
        fetched[i] = t
        return t
    }

    private func playNext() {
        guard reading != nil else { return }
        let me = round
        let i = next
        next += 1
        guard let piece = fetch(i) else {
            stop()
            return
        }
        Task { [weak self] in
            let file = await piece.value
            guard let self, self.round == me else { return }
            guard let file else {
                self.stop()
                self.failed("Read aloud failed")
                return
            }
            _ = self.fetch(i + 1)
            do { try self.player.play(file) } catch {
                self.stop()
                self.failed("Read aloud failed")
            }
        }
    }
}
