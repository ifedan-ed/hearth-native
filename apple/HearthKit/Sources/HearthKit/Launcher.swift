// The account's apps mapped to the app's navigation (docs/design.md,
// "Navigation"): where each opens, and which are main places (the
// phones' tabs, the top of the sidebar) and which are listed under More.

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
    /// The page it lands on (a path of Hearth's web app).
    public let next: String

    public init(_ ticket: WebTicket) throws {
        guard let url = URL(string: ticket.exchangeUrl) else { throw PasskeyError.malformed("exchangeUrl") }
        exchange = url
        next = ticket.next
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

/// The app's places for an account: Home and Files are native and always
/// there; Mail and Calendar are main places when the account has them;
/// the rest are More's list (phones) or the sidebar's Apps (iPad, Mac).
/// The web's Dashboard is left out: the native Home takes its place.
public enum Navigation {
    /// The main web places, in this order, when the account has them.
    static let main = ["mail", "calendar"]
    /// How many of them a phone's tab bar holds beside Home, Files and More.
    public static let mainOnPhones = 1
    static let dashboard = "home"

    /// The account's main web places (Mail, Calendar), in that order.
    public static func mainApps(_ account: Account) -> [LauncherItem] {
        let items = Launcher.items(for: account)
        return main.compactMap { id in items.first { $0.id == id } }
    }

    /// The phones' tabs beyond Home and Files.
    public static func phoneTabs(_ account: Account) -> [LauncherItem] {
        Array(mainApps(account).prefix(mainOnPhones))
    }

    /// The rest, in the account's order: everything that is not Files,
    /// the Dashboard, or one of `shown`.
    public static func rest(_ account: Account, shown: [LauncherItem]) -> [LauncherItem] {
        let ids = Set(shown.map(\.id))
        return Launcher.items(for: account).filter { $0.id != "files" && $0.id != dashboard && !ids.contains($0.id) }
    }
}
