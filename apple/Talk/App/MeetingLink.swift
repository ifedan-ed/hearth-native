// A Talk meeting's link opened in Hearth Talk (a universal link: Hearth's
// apple-app-site-association names Talk for /meet/...). The meeting is
// joined on the core of the server Talk is signed in to when the link is
// that server's (as oneself); otherwise on a core of the link's own server
// that keeps nothing, as a guest under a typed name.

import Foundation
import HearthCore
import HearthKit
import TalkKit

/// A meeting to show: its model and the call's media.
@MainActor
struct MeetingLink: Identifiable {
    let id = UUID()
    let model: MeetingModel
    let media: LiveKitMeeting

    /// The meeting `url` names, or nil when it is not a meeting's link.
    /// `signedIn`: Talk's own core and the server it was made with.
    static func open(_ url: URL, signedIn: (core: Hearth, origin: URL)?) -> MeetingLink? {
        guard let token = meetingToken(link: url.absoluteString),
              let origin = ServerAddress.origin(url.absoluteString) else { return nil }
        let core: Hearth
        if let signedIn, ServerAddress.origin(signedIn.origin.absoluteString) == origin {
            core = signedIn.core
        } else {
            guard let guest = try? guestCore(origin: origin) else { return nil }
            core = guest
        }
        let media = LiveKitMeeting()
        return MeetingLink(model: MeetingModel(meeting: core.meeting(token: token, guest: nil), media: media), media: media)
    }

    /// A core of `origin` for a guest: a folder of its own in the caches,
    /// secrets in memory only.
    private static func guestCore(origin: String) throws -> Hearth {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("meeting-guest", isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let config = CoreConfig(origin: origin, dataDir: dir.path, platform: Device.platform, build: Device.build,
                                version: Device.version, deviceName: Device.name)
        return try Hearth(config: config, secrets: Forgotten(), observer: CoreEvents())
    }

    /// Secrets kept for the meeting alone.
    private final class Forgotten: SecretStore, @unchecked Sendable {
        private var kept: [String: String] = [:]
        private let lock = NSLock()
        func get(key: String) -> String? { lock.withLock { kept[key] } }
        func set(key: String, value: String) { lock.withLock { kept[key] = value } }
        func delete(key: String) { lock.withLock { _ = kept.removeValue(forKey: key) } }
    }
}
