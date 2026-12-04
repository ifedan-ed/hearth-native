// Read aloud (docs/plans/native-everything.md, section 3): the core cuts
// the book into the pieces the web reads (sentences, short ones joined,
// long ones cut; hearth-core-reader's speech.rs) and walks them chapter
// after chapter (ReadAloud); the platform's voice speaks each piece
// (SpeechEngine: AVSpeechSynthesizer on Apple platforms) and, when it
// ends, this controller asks for the next. The page follows the piece
// being read (``AloudController/piece``).

import Foundation
import HearthCore
import Observation

/// The system's voice, as read aloud uses it. The engine tells when a
/// piece ends by itself (not when stopped or replaced).
@MainActor
public protocol SpeechEngine: AnyObject {
    /// Called when the piece last given has been spoken to its end.
    var finished: (@MainActor () -> Void)? { get set }
    /// Speaks `text` now, replacing anything being spoken. `language`:
    /// the book's (BCP 47, or empty); `settings`: the voice and speed.
    func speak(_ text: String, language: String, settings: SpeechSettings)
    func pause()
    func resume()
    func stop()
}

/// The speed setting (0.5 to 3, 1 the voice's normal pace) as a rate of
/// the platform's scale, given its minimum, normal and maximum (Apple's
/// AVSpeechUtterance rates: 0, 0.5 and 1): halving and doubling are the
/// two ends' halfway points, so 0.5 is half the normal rate and 3 the
/// fastest the voice goes.
public enum SpeechRate {
    /// The speed's bounds (the web's and the core's).
    public static let slowest = 0.5
    public static let fastest = 3.0

    public static func rate(speed: Double, minimum: Float, normal: Float, maximum: Float) -> Float {
        let s = min(max(speed, slowest), fastest)
        if s <= 1 { return max(minimum, normal * Float(s)) }
        return normal + (maximum - normal) * Float((s - 1) / (fastest - 1))
    }
}

/// One run of read aloud through a book.
@MainActor
@Observable
public final class AloudController {
    public enum State: Equatable, Sendable {
        /// Not reading.
        case stopped
        /// Waiting for the first piece (a chapter's text from Hearth).
        case starting
        case playing
        case paused
    }

    public private(set) var state: State = .stopped
    /// The piece being read (the page highlights it and keeps it in view).
    public private(set) var piece: AloudPieceInfo?
    /// A short message about something that failed, shown once.
    public var notice: String?

    @ObservationIgnored private let run: any ReadAloudProtocol
    @ObservationIgnored private let engine: any SpeechEngine
    @ObservationIgnored private let language: String
    @ObservationIgnored private let settings: @MainActor () -> SpeechSettings
    /// Counts each piece handed to the engine: an end reported for an
    /// older piece (skipped past meanwhile) is ignored.
    @ObservationIgnored private var spoken = 0

    /// `run`: the core's walk through the book; `settings`: read for each
    /// piece, so a change in Settings applies from the next sentence.
    public init(run: any ReadAloudProtocol, engine: any SpeechEngine, language: String,
                settings: @escaping @MainActor () -> SpeechSettings) {
        self.run = run
        self.engine = engine
        self.language = language
        self.settings = settings
        engine.finished = { [weak self] in self?.pieceEnded() }
    }

    /// Reading or paused (the player's controls show).
    public var isActive: Bool { state != .stopped }

    /// Starts at the piece holding `offset` of `chapter` (the first words
    /// on screen).
    public func start(chapter: Int64, offset: UInt32) async {
        state = .starting
        do {
            speak(try await run.start(chapter: chapter, offset: offset))
        } catch {
            fail(error)
        }
    }

    /// The next piece now. Any end the voice reports for the piece being
    /// left is void from here (``spoken``), so a skip steps once.
    public func next() async {
        guard isActive else { return }
        spoken += 1
        do {
            speak(try await run.next())
        } catch {
            fail(error)
        }
    }

    /// The piece before now (the first one again at the start).
    public func previous() async {
        guard isActive else { return }
        spoken += 1
        if let p = await run.previous() { speak(p) }
    }

    public func pause() {
        guard state == .playing else { return }
        engine.pause()
        state = .paused
    }

    public func resume() {
        guard state == .paused else { return }
        engine.resume()
        state = .playing
    }

    /// Play/pause in one (the lock screen's and headphones' toggle).
    public func toggle() {
        state == .playing ? pause() : resume()
    }

    public func stop() {
        spoken += 1
        engine.stop()
        state = .stopped
        piece = nil
    }

    /// The notice was shown.
    public func noticeSeen() {
        notice = nil
    }

    /// A piece to the voice; none: the book ended.
    private func speak(_ p: AloudPieceInfo?) {
        guard let p else {
            stop()
            return
        }
        spoken += 1
        piece = p
        state = .playing
        engine.speak(p.text, language: language, settings: settings())
    }

    /// The voice finished a piece: on to the next, unless it was replaced
    /// or stopped meanwhile.
    private func pieceEnded() {
        guard state == .playing else { return }
        let ended = spoken
        Task {
            guard ended == spoken else { return }
            await next()
        }
    }

    private func fail(_ error: any Error) {
        notice = CoreErrors.message(error)
        stop()
    }
}
