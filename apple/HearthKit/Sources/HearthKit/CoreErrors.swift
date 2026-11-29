// The words shown for the core's errors.

import Foundation
import HearthCore

/// What a screen shows in place when a call fails.
public enum CoreErrors {
    /// Hearth's own message when it refused; a short label otherwise.
    public static func message(_ error: any Error) -> String {
        switch error as? CoreError {
        case .Offline: "Not connected"
        case .SignedOut: "Signed out"
        case .Wiped: "This device was wiped"
        case .UpdateRequired: "Update Hearth"
        case .Refused(_, _, let message): message
        case .Internal(let message): message
        case nil: String(describing: error)
        }
    }
}
