// What another app shared to Hearth Talk, from the box its share extension
// fills (ShareBox) to the chat the person chooses on Send to.

import Foundation
import Observation
import ShareKit

/// The share Send to asks a chat for: the oldest waiting, then the next.
/// It waits in the box through a sign-in, and when Talk is closed.
@MainActor
@Observable
public final class SharesModel {
    /// A file as a chat takes it: its type and a picture's size.
    public struct Measure: Sendable {
        public let mime: String
        public let width: UInt32
        public let height: UInt32

        public init(mime: String, width: UInt32 = 0, height: UInt32 = 0) {
            self.mime = mime
            self.width = width
            self.height = height
        }
    }

    /// The share Send to is open for.
    public private(set) var waiting: WaitingShare?
    /// The box; nil: this build has none (a test's app model).
    @ObservationIgnored let box: ShareBox?
    /// Reads a file's type and size (the app's, by the system's image reader).
    @ObservationIgnored let measure: @Sendable (URL) -> Measure
    /// The shares whose files are being sent: not offered again meanwhile.
    @ObservationIgnored private var sending: Set<String> = []

    public init(box: ShareBox?, measure: @escaping @Sendable (URL) -> Measure) {
        self.box = box
        self.measure = measure
    }

    /// Looks in the box (Talk came to the front, or a share came while it
    /// was there). The share already asked about stays.
    public func look() {
        guard let box else { return }
        let all = box.waiting().filter { !sending.contains($0.id) }
        if let waiting, all.contains(where: { $0.id == waiting.id }) { return }
        waiting = all.first
    }

    /// Send to's Cancel: the share and its copies go.
    public func cancel() {
        guard let share = waiting else { return }
        box?.remove(share.id)
        waiting = nil
        look()
    }

    /// The share, now being sent to the chat chosen for it.
    func take() -> WaitingShare? {
        guard let share = waiting else { return nil }
        sending.insert(share.id)
        waiting = nil
        return share
    }

    /// `share` was dealt with whole: nothing of it stays, and the next one
    /// is asked about.
    func finished(_ share: WaitingShare) {
        box?.remove(share.id)
        sending.remove(share.id)
        look()
    }

    /// `share` could not be sent now: what is left of it is asked about
    /// again when Talk is next in front.
    func putBack(_ share: WaitingShare) {
        sending.remove(share.id)
    }

    /// A wiped device keeps no share.
    func wipe() {
        box?.removeAll()
        waiting = nil
    }
}
