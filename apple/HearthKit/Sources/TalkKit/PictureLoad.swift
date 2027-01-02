// A chat's pictures (photos, stickers, GIFs, a link card's) as they come to
// the screen: one that could not be fetched is asked for again while it is
// shown, as Android's Talk does (chat/PictureRetry.kt).

import Foundation
import HearthCore
import Observation

/// When a picture that could not be fetched is asked for again.
public enum PictureRetry {
    /// The pauses between the tries; the last one from then on.
    static let pauses: [Duration] = [1, 2, 4, 8, 15, 30].map { .seconds($0) }

    /// Hearth's own no (removed, not found, signed out): asking again
    /// changes nothing.
    static func refused(_ error: any Error) -> Bool {
        switch error as? CoreError {
        case .Refused(let status, _, _): status < 500 && ![408, 425, 429].contains(status)
        case .SignedOut, .Wiped, .UpdateRequired: true
        case .Offline, .Internal, nil: false
        }
    }

    /// The pause before the next try, after `tries` that failed before
    /// this `error`; nil: it is left. No connection and a busy Hearth are
    /// waited out. Anything else (a file that does not open, a full
    /// device) would be fetched whole each time, so it ends with the pauses.
    static func pause(after error: any Error, tries: Int) -> Duration? {
        if refused(error) { return nil }
        switch error as? CoreError {
        case .Offline, .Refused: return pauses[min(tries, pauses.count - 1)]
        default: return tries < pauses.count ? pauses[tries] : nil
        }
    }
}

/// One picture's place on the screen: the file it shows, fetched and asked
/// for again. The view runs ``run(_:sent:sleep:fetch:)`` while it is on the
/// screen and anew when the connection is back (``TalkAppModel/streams``).
@MainActor
@Observable
public final class PictureLoad {
    /// The file, once it is on the device.
    private var got: URL?
    /// What the place shows: a cell is used again for another message.
    private var item: String?
    /// Whether it was sent when last asked for.
    @ObservationIgnored private var sent = false
    /// Hearth said no: not asked again.
    @ObservationIgnored private var refused = false

    public init() {}

    /// The picture of `item`, once it is here.
    public func file(of item: String) -> URL? { item == self.item ? got : nil }

    /// Fetches the picture of `item` until it is here, refused, or the
    /// caller's task ends. One's own message is on Hearth only once it is
    /// `sent`: what Hearth said before that does not count after. A
    /// picture already shown stays, whatever a later try says.
    public func run(_ item: String, sent: Bool = true,
                    sleep: @MainActor (Duration) async throws -> Void = { try await Task.sleep(for: $0) },
                    fetch: @MainActor () async throws -> URL) async {
        if item != self.item {
            self.item = item
            got = nil
            refused = false
        } else if sent != self.sent {
            refused = false
        }
        self.sent = sent
        var tries = 0
        while got == nil, !refused, !Task.isCancelled {
            do {
                let file = try await fetch()
                // Also from a task ended meanwhile: the picture is here.
                if item == self.item { got = file }
                return
            } catch {
                // An ended task's failure is nobody's: another asks by now.
                if Task.isCancelled { return }
                refused = PictureRetry.refused(error)
                guard let pause = PictureRetry.pause(after: error, tries: tries) else { return }
                tries += 1
                do { try await sleep(pause) } catch { return }
            }
        }
    }
}
