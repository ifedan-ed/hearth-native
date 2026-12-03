// The app handoff (one sign-in for Hearth and Hearth Talk): Talk asks
// Hearth's app for a sign-in by Hearth's URL scheme; Hearth's app, once the
// person allows it, asks Hearth for a one-time code (app_handoff, a minute,
// once) and returns it with its server's address by Talk's URL scheme;
// Talk keeps that server and exchanges the code for a session of its own
// (sign_in_handoff). The code never leaves the device. Talk's sign-out
// ends only Talk's session; Hearth's ends both. The two apps share no
// group: the links are all that passes between them.

import Foundation
import HearthCore

public enum AppHandoff {
    /// The one client Hearth's app hands a sign-in to.
    public static let client = "talk"
    /// Hearth's app's scheme, and Talk's.
    public static let hearthScheme = "hearth"
    public static let talkScheme = "hearthtalk"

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
    /// returns it to Talk with the server it is for.
    public static func allow(core: any HearthProtocol, server: String) async throws -> URL {
        let code = try await core.appHandoff(client: client)
        var parts = URLComponents()
        parts.scheme = talkScheme
        parts.host = "handoff"
        parts.queryItems = [URLQueryItem(name: "code", value: code), URLQueryItem(name: "server", value: server)]
        return parts.url!
    }

    /// Hearth's answer as Talk reads it.
    public struct Answer: Equatable, Sendable {
        public let code: String
        /// The server's origin (checked as the Server field checks one).
        public let server: String
    }

    /// Talk's side: Hearth's answer, or nil for any other link.
    public static func answer(in url: URL) -> Answer? {
        guard url.scheme == talkScheme, url.host == "handoff",
              let items = URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems,
              let code = items.first(where: { $0.name == "code" })?.value, !code.isEmpty,
              let server = items.first(where: { $0.name == "server" })?.value.flatMap(ServerAddress.origin) else { return nil }
        return Answer(code: code, server: server)
    }
}
