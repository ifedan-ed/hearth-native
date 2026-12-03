// The attach sheet's state: the strip of recent photos and the ones
// chosen in it, numbered in the order they were tapped. Camera, Photo
// library and Files are the system's own pickers (the app's views).

import Foundation
import Observation

@MainActor
@Observable
public final class AttachModel {
    /// The recent photos' ids (the photo library's, or the samples'),
    /// newest first.
    public private(set) var recent: [String]
    /// The chosen photos, in the order they were tapped.
    public private(set) var chosen: [String] = []
    /// At most this many go at once (as the system's picker allows).
    public static let limit = 10

    public init(recent: [String] = []) {
        self.recent = recent
    }

    /// The photo library answered (or changed).
    public func show(recent: [String]) {
        self.recent = recent
        chosen.removeAll { !recent.contains($0) }
    }

    /// Chooses a photo, or lets it go (the later ones move up a number).
    public func toggle(_ id: String) {
        if let i = chosen.firstIndex(of: id) {
            chosen.remove(at: i)
        } else if chosen.count < Self.limit {
            chosen.append(id)
        }
    }

    /// The number shown on a chosen photo's check (1 for the first).
    public func number(of id: String) -> Int? {
        chosen.firstIndex(of: id).map { $0 + 1 }
    }

    /// Send shows once something is chosen.
    public var canSend: Bool { !chosen.isEmpty }

    /// The sheet closed or the photos went.
    public func clear() {
        chosen = []
    }
}
