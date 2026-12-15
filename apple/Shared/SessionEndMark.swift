// The mark an extension leaves when it is the one that hears the session
// ended (HearthKit's SessionEnd), kept with the values the app and its
// extensions share (GroupStore). The app takes it at start and at its own
// session's end, and does then what only it can (Startup, DeviceWipe).

import Foundation
import HearthKit

enum SessionEndMark {
    private static let key = "session-ended"

    /// The extension's side: the session ended this way.
    static func leave(_ end: SessionEnd) {
        let kept = GroupStore.get(key).flatMap(SessionEnd.init(rawValue:))
        GroupStore.set(key, SessionEnd.mark(kept: kept, new: end).rawValue)
    }

    /// The app's side: the mark, removed as it is read.
    static func take() -> SessionEnd? {
        guard let end = GroupStore.get(key).flatMap(SessionEnd.init(rawValue:)) else { return nil }
        GroupStore.set(key, nil)
        return end
    }
}
