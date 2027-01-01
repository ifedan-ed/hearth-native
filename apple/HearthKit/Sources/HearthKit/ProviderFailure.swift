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
    /// The person cancelled the upload in Hearth: the Files app keeps its
    /// own copy and does not ask for it again.
    case givenUp

    /// What the Files app is told after the extension sent an upload and
    /// the transfer stands in `state` (nil: no such transfer any more):
    /// nil only when Hearth has the bytes. Anything else is a failure the
    /// Files app must hear of, or it shows the edit as saved and later
    /// puts Hearth's version over it: still waiting (Hearth out of reach)
    /// is tried again later; refused or in conflict stays the person's to
    /// settle in the app; one they stopped is let go.
    public static func afterUpload(_ state: TransferState?) -> ProviderFailure? {
        switch state {
        case .done: nil
        case .queued: .serverUnreachable
        case .cancelled: .givenUp
        case .failed, .conflict, nil: .cannotSynchronize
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

    /// The start of these keys in the shared settings.
    public static let storePrefix = "provider."

    /// The upload queued when the system first asked for this change of
    /// `item` (`stamp`: which change, empty for a new file), whatever came
    /// of it but done long ago (nil then, and for a new change). The
    /// system asks again after every answer but success; queuing its bytes
    /// each time brought back an upload the person had cancelled, and put
    /// a refused or conflicting one in Transfers once more.
    @MainActor
    public static func asked(_ item: String, stamp: String, core: any HearthProtocol, store: any SettingsStore) throws -> TransferInfo? {
        guard let kept = store.string(key(item, core))?.split(separator: "|", maxSplits: 1, omittingEmptySubsequences: false),
              kept.count == 2, kept[1] == stamp, let id = Int64(kept[0]) else { return nil }
        return try core.transfers().first { $0.id == id }
    }

    /// Remembers `transfer` as the upload of this change of `item`; nil:
    /// Hearth has it, nothing is remembered.
    @MainActor
    public static func remember(_ transfer: Int64?, _ item: String, stamp: String, core: any HearthProtocol, store: any SettingsStore) {
        store.set(transfer.map { "\($0)|\(stamp)" }, key(item, core))
    }

    /// Transfer ids are the account's own.
    private static func key(_ item: String, _ core: any HearthProtocol) -> String {
        "\(storePrefix)\(core.account()?.userId ?? 0).\(item)"
    }

    /// Which edit of a file `contents` is: the version it started from,
    /// and the edited file's size and time (the same each time the system
    /// asks for the same edit).
    public static func stamp(base: Data, contents: URL) -> String {
        let a = try? FileManager.default.attributesOfItem(atPath: contents.path)
        let size = a?[.size].map { "\($0)" } ?? ""
        let time = (a?[.modificationDate] as? Date)?.timeIntervalSince1970 ?? 0
        return "\(base.base64EncodedString())|\(size)|\(Int64(time * 1000))"
    }
}
