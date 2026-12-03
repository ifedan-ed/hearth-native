// The app handoff (one sign-in for Hearth and Hearth Talk): Talk asks
// Hearth's app for a sign-in by Hearth's URL scheme; Hearth's app, once the
// person allows it, asks Hearth for a one-time code (app_handoff, a minute,
// once) and returns it by Talk's URL scheme; Talk exchanges it for a
// session of its own (sign_in_handoff). The code never leaves the device.
// Talk's sign-out ends only Talk's session; Hearth's ends both.

import Foundation
import HearthCore

public enum AppHandoff {
    /// The one client Hearth's app hands a sign-in to.
    public static let client = "talk"
    /// Hearth's app's scheme, and Talk's.
    public static let hearthScheme = "hearth"
    public static let talkScheme = "hearthtalk"
    /// The App Group's key where Hearth's app keeps the signed-in name (for
    /// Talk's "Continue as"; never a token). Cleared at sign-out.
    public static let nameKey = "handoff-name"

    /// What Talk opens: Hearth's app asked for a sign-in for Talk.
    public static var request: URL {
        URL(string: "\(hearthScheme):///handoff?client=\(client)")!
    }

    /// Hearth's side: the link is a handoff asked for by Talk (the only
    /// client; anything else is no handoff).
    public static func isRequest(_ url: URL) -> Bool {
        guard url.scheme == hearthScheme, url.path == "/handoff",
              let items = URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems else { return false }
        return items.contains { $0.name == "client" && $0.value == client }
    }

    /// Hearth's side, after Allow: the code from Hearth, as the link that
    /// returns it to Talk.
    public static func allow(core: any HearthProtocol) async throws -> URL {
        let code = try await core.appHandoff(client: client)
        var parts = URLComponents()
        parts.scheme = talkScheme
        parts.host = "handoff"
        parts.queryItems = [URLQueryItem(name: "code", value: code)]
        return parts.url!
    }

    /// Talk's side: the code in Hearth's answer, or nil for any other link.
    public static func code(in url: URL) -> String? {
        guard url.scheme == talkScheme, url.host == "handoff" else { return nil }
        return URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems?
            .first { $0.name == "code" }?.value.flatMap { $0.isEmpty ? nil : $0 }
    }
}
