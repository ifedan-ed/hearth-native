// The app handoff (one sign-in for Hearth and Hearth Talk): Talk asks
// Hearth's app for a sign-in by Hearth's URL scheme, with a nonce it made
// for this one request; Hearth's app, once the person allows it, asks
// Hearth for a one-time code (app_handoff, a minute, once) and leaves it,
// with its server's address and the nonce, where only the two apps can
// read (a Keychain group of their team: the apps' HandoffBox), then opens
// Talk by its URL scheme with nothing in the link; Talk takes the answer
// from there, keeps that server and exchanges the code for a session of
// its own (sign_in_handoff). Talk's sign-out ends only Talk's session;
// Hearth's ends both.
//
// A URL scheme can be claimed and opened by any app, so no link carries
// anything worth having: the request holds a nonce, the return nothing.
// And Talk takes an answer only as the reply to a request it has just
// made itself (HandoffWait): signed out, within the wait, with the
// request's nonce.

import Foundation
import HearthCore

public enum AppHandoff {
    /// The one client Hearth's app hands a sign-in to.
    public static let client = "talk"
    /// Hearth's app's scheme, and Talk's.
    public static let hearthScheme = "hearth"
    public static let talkScheme = "hearthtalk"

    /// What Talk opens: Hearth's app asked for a sign-in for Talk, the
    /// answer to carry `nonce`.
    public static func request(nonce: String) -> URL {
        var parts = URLComponents(string: "\(hearthScheme):///handoff")!
        parts.queryItems = [URLQueryItem(name: "client", value: client), URLQueryItem(name: "nonce", value: nonce)]
        return parts.url!
    }

    /// Hearth's side: the nonce of a handoff asked for by Talk (the only
    /// client), or nil for any other link.
    public static func requestNonce(in url: URL) -> String? {
        guard url.scheme == hearthScheme, url.path == "/handoff",
              let items = URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems,
              items.contains(where: { $0.name == "client" && $0.value == client }),
              let nonce = items.first(where: { $0.name == "nonce" })?.value, !nonce.isEmpty else { return nil }
        return nonce
    }

    /// Hearth's side, after Allow: the code from Hearth with the server it
    /// is for and the request's nonce. The app puts it where only Talk
    /// reads (HandoffBox), then opens `returned`.
    public static func allow(core: any HearthProtocol, server: String, nonce: String) async throws -> Answer {
        Answer(code: try await core.appHandoff(client: client), server: server, nonce: nonce)
    }

    /// What Hearth's app opens once the answer is in the box: Talk, told
    /// to look. The link itself carries nothing.
    public static var returned: URL { URL(string: "\(talkScheme)://handoff")! }

    /// Talk's side: the link says an answer waits in the box.
    public static func isReturn(_ url: URL) -> Bool {
        url.scheme == talkScheme && url.host == "handoff"
    }

    /// Hearth's answer, as it lies in the box.
    public struct Answer: Equatable, Sendable, Codable {
        public let code: String
        /// The server's address, as Hearth's app has it.
        public let server: String
        /// The nonce of the request it answers.
        public let nonce: String

        public init(code: String, server: String, nonce: String) {
            self.code = code
            self.server = server
            self.nonce = nonce
        }
    }
}

/// Talk's side of the handoff: the one request Talk has made and waits an
/// answer for. Kept in memory only (a new process has asked for nothing).
/// An answer is taken once, and only when all of these hold:
/// - Talk is signed out (a signed-in Talk never changes server or account
///   because of a link);
/// - Talk opened a request no longer than `wait` ago;
/// - the answer carries that request's nonce.
@MainActor
public final class HandoffWait {
    /// How long an answer is waited for: the person's tap on Allow in
    /// Hearth's app, and the minute Hearth's code lives.
    public static let wait: TimeInterval = 120

    private var pending: (nonce: String, asked: Date)?

    public init() {}

    /// A new request (replacing one not answered): the link to open.
    public func ask(now: Date = .now) -> URL {
        // 122 random bits from the system's generator.
        let nonce = UUID().uuidString
        pending = (nonce, now)
        return AppHandoff.request(nonce: nonce)
    }

    /// `answer` (what the box held) when it is the reply to the pending
    /// request and Talk is signed out, its server read as the Server field
    /// reads one; nil for anything else. A taken answer ends the request.
    public func take(_ answer: AppHandoff.Answer?, signedIn: Bool, now: Date = .now) -> AppHandoff.Answer? {
        guard let answer, !answer.code.isEmpty, let server = ServerAddress.origin(answer.server), !signedIn, let pending,
              now.timeIntervalSince(pending.asked) <= Self.wait, now >= pending.asked,
              answer.nonce == pending.nonce else { return nil }
        self.pending = nil
        return AppHandoff.Answer(code: answer.code, server: server, nonce: answer.nonce)
    }
}
