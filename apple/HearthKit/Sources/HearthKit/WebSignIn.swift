// Signing in on the server's own web page, in the system's browser sheet:
// the way to a passkey on every server but the ones built into the app (an
// iPhone app may ask for passkeys only for the domains in its entitlement),
// and to the organisation's sign-in. The core keeps the secrets and checks
// the answer (core/crates/session/src/browser.rs); the app shows the page.

import Foundation
import HearthCore

/// What a server's sign-in page offers the apps (`webSignin` of its answer
/// to GET /api/v1/apps/native); a server from before it has none.
public struct WebSignIn: Equatable, Sendable {
    /// The page can ask for a passkey (https and a host name).
    public let passkeys: Bool
    /// The organisation's sign-in there: its name; nil when it is off.
    public let sso: String?

    public init(passkeys: Bool, sso: String?) {
        self.passkeys = passkeys
        self.sso = sso
    }

    init?(_ json: Any?) {
        guard let o = json as? [String: Any] else { return nil }
        self.init(passkeys: o["passkeys"] as? Bool ?? false,
                  sso: (o["sso"] as? String).flatMap { $0.isEmpty ? nil : $0 })
    }
}

/// How this server's passkeys can be asked for: by the app itself
/// (`native`: its domain is one of the app's), on the server's own page
/// (`web`), or both. With neither there is no passkey button.
public struct PasskeyWays: Equatable, Sendable {
    public let native: Bool
    public let web: WebSignIn?

    public init(native: Bool, web: WebSignIn?) {
        self.native = native
        self.web = web
    }

    public var offered: Bool { native || web?.passkeys == true }
}

/// The app as Hearth knows it on that page, and the scheme it comes back by.
public struct WebSignInApp: Equatable, Sendable {
    public let client: String
    public let scheme: String

    public static let hearth = WebSignInApp(client: "hearth", scheme: AppHandoff.hearthScheme)
    public static let talk = WebSignInApp(client: "talk", scheme: AppHandoff.talkScheme)
}

/// Shows a page in the system's browser sheet until it goes to an address
/// of `scheme`, and answers that address. Throws `CancellationError` when
/// the person closes the sheet.
@MainActor
public protocol PagePresenter {
    func answer(from page: URL, scheme: String) async throws -> URL
}

extension Account {
    /// "Signed in as Ada (ada)": the name and the username that tells two
    /// accounts of one name apart.
    public var signedInAs: String {
        displayName.isEmpty || displayName == username ? "Signed in as \(username)" : "Signed in as \(displayName) (\(username))"
    }
}
