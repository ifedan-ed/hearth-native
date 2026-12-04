// How a session ended when the app itself was not there to see it. Hearth
// answers 401 to whichever process calls first; when that is the File
// Provider extension, its core forgets the session and deletes the
// account's store, but only the app can remove the rest (the Files
// domain with its materialised files, Spotlight's entries, the web
// places' data, and on a wipe everything else: DeviceWipe). So the
// extension leaves a mark, and the app acts on it at its next start or
// when it next hears of the session's end.

import Foundation

public enum SessionEnd: String, Sendable {
    /// Hearth ended the session (401 `unauthorized`).
    case signedOut = "signed-out"
    /// Hearth wiped this device (401 `device_wiped`).
    case wiped

    /// The mark to keep when `new` is seen and `kept` is already there: a
    /// wipe is never replaced by a sign-out seen after it.
    public static func mark(kept: SessionEnd?, new: SessionEnd) -> SessionEnd {
        kept == .wiped ? .wiped : new
    }

    /// Whether the app acts on a mark found at start: only with no session
    /// kept. A session kept then was made after the mark (the extension's
    /// core removed the ended one as it left the mark), and nothing of a
    /// new session is the ended one's to remove.
    public static func applies(sessionKept: Bool) -> Bool {
        !sessionKept
    }
}
