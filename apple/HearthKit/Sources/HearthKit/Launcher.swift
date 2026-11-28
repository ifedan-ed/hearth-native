// The launcher: the account's apps, in Hearth's order.

import Foundation
import HearthCore

/// Where an app of the launcher opens.
public enum AppDestination: Equatable, Sendable {
    /// Native in this app.
    case files
    /// Not native yet: Hearth's web screen at `path` (AppModel.openWeb).
    case web(path: String)
}

/// One app of the launcher.
public struct LauncherItem: Identifiable, Equatable, Sendable {
    /// Hearth's id of the app (`files`, `mail`).
    public let id: String
    public let name: String
    public let destination: AppDestination
}

/// A screen of Hearth's that is not native yet, opened signed in: the
/// core's one-time web ticket, sent as a form to its exchange, which
/// answers with a redirect to the screen (`next`).
public struct WebScreen: Identifiable, Equatable, Sendable {
    public let id = UUID()
    /// Where the form goes (POST).
    public let exchange: URL
    /// The form: `ticket` and `next`, application/x-www-form-urlencoded.
    public let form: Data

    init(_ ticket: WebTicket) throws {
        guard let url = URL(string: ticket.exchangeUrl) else { throw PasskeyError.malformed("exchangeUrl") }
        exchange = url
        form = Data(Self.formEncoded([("ticket", ticket.ticket), ("next", ticket.next)]).utf8)
    }

    /// x-www-form-urlencoded: everything but unreserved characters escaped.
    static func formEncoded(_ fields: [(String, String)]) -> String {
        let allowed = CharacterSet(charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-._~")
        return fields.map { k, v in
            "\(k)=\(v.addingPercentEncoding(withAllowedCharacters: allowed) ?? v)"
        }.joined(separator: "&")
    }
}

/// The launcher's items for an account.
public enum Launcher {
    /// The apps that are native in this build, by Hearth's id.
    static let native: [String: AppDestination] = ["files": .files]

    public static func items(for account: Account) -> [LauncherItem] {
        account.apps.map { app in
            LauncherItem(id: app.id, name: app.name, destination: native[app.id] ?? .web(path: app.path))
        }
    }
}
