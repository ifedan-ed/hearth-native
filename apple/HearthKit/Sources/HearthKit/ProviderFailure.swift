// What the system's Files app is told when the File Provider extension
// cannot do something. The Files app understands only its own error
// codes (NSFileProviderError): anything else, a core error passed through
// as it came, shows as "Content Unavailable … unknown error" with nothing
// the person can do. So every failure is mapped here to the one case the
// Files app acts on (offer to retry, ask to sign in, drop the item...).
// The extension turns the case into NSFileProviderError; this file has no
// FileProvider import so the mapping is tested on Linux too.

import Foundation
import HearthCore

/// The Files app's reading of a failure (NSFileProviderError.Code's cases
/// the extension uses, one to one).
public enum ProviderFailure: Equatable, Sendable {
    /// Hearth cannot be reached now: the Files app retries later.
    case serverUnreachable
    /// No session on this device, or Hearth ended it: open the app.
    case notAuthenticated
    /// The item is not on Hearth (or not on this device) any more.
    case noSuchItem
    /// An item of that name is already in the folder.
    case filenameCollision
    /// The account's storage is full.
    case insufficientQuota
    /// Hearth refused the change, or the device's store failed: the item
    /// stays as it was and the system tries again later.
    case cannotSynchronize

    /// What the Files app is told after the extension sent an upload and
    /// the transfer stands in `state` (nil: no such transfer any more):
    /// nil only when Hearth has the bytes. Anything else is a failure the
    /// Files app must hear of, or it shows the edit as saved and later
    /// puts Hearth's version over it: still waiting (Hearth out of reach)
    /// is tried again later; refused, in conflict or stopped stays the
    /// person's to settle in the app.
    public static func afterUpload(_ state: TransferState?) -> ProviderFailure? {
        switch state {
        case .done: nil
        case .queued: .serverUnreachable
        case .failed, .conflict, .cancelled, nil: .cannotSynchronize
        }
    }

    /// The case for an error the extension met.
    public static func of(_ error: any Error) -> ProviderFailure {
        guard let e = error as? CoreError else { return .cannotSynchronize }
        switch e {
        case .Offline: return .serverUnreachable
        case .SignedOut, .Wiped: return .notAuthenticated
        // An app too old for Hearth: the app shows the update; the Files
        // app's place waits for it.
        case .UpdateRequired: return .cannotSynchronize
        case .Refused(let status, _, _):
            switch status {
            case 401: return .notAuthenticated
            case 404, 410: return .noSuchItem
            case 409: return .filenameCollision
            case 507: return .insufficientQuota
            case 500...: return .serverUnreachable
            default: return .cannotSynchronize
            }
        case .Internal: return .cannotSynchronize
        }
    }
}

/// What the extension does when the Files app asks again for something
/// it already asked for (the system repeats a request whose answer it
/// did not get: the extension was stopped, the answer came too late).
public enum ProviderRetry {
    /// The upload already waiting for a new file at `path`, if any: a
    /// repeated request to create the file goes on with it, where queuing
    /// its bytes again made a second file on Hearth ("name (2)") or a
    /// conflict with the first.
    public static func waitingUpload(to path: String, in transfers: [TransferInfo]) -> Int64? {
        transfers.first { $0.kind == .upload && $0.remote == path && ($0.state == .queued || $0.state == .failed) }?.id
    }
}
