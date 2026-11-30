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
    /// Its name in the bar (a file's), when the opener knows it.
    public let title: String?

    public init(_ ticket: WebTicket, title: String? = nil) throws {
        guard let url = URL(string: ticket.exchangeUrl) else { throw PasskeyError.malformed("exchangeUrl") }
        exchange = url
        next = ticket.next
        self.title = title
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

/// The app's places for an account (Maintainer, 2026-11-29: "App must not have
/// everything. Just things people need to be on mobile", "Talk in mobile
/// too"; 2026-11-30: "No notes? It's important."): Home and Files are
/// native and always there; the reader's Library (everyone with Files has
/// it; Hearth lists no app of its own for it), Notes, Talk and Mail are
/// web places when the account has them.
/// Office documents, PDFs and books open from Files; contacts, calendars
/// and tasks sync into the system's apps; the rest stays on the web.
public enum Navigation {
    /// The web places, in this order: the place, the app of Hearth's that
    /// brings it, its web path, and its name when not that app's.
    static let places: [(id: String, needs: String, path: String, name: String?)] = [
        ("reader", "files", "/files/library", "Library"), ("notes", "notes", "/notes", nil),
        ("talk", "talk", "/talk", nil), ("mail", "mail", "/mail", nil),
    ]

    /// The Library's place id.
    public static let library = "reader"

    /// Notes' page for a new note (a page in the last section used).
    public static let newNotePath = "/notes/new"

    /// The account's web places, in that order: a name for each, and the
    /// path the app opens. The tablets' sidebar lists them all.
    public static func webPlaces(_ account: Account) -> [LauncherItem] {
        places.compactMap { p in
            account.apps.first { $0.id == p.needs }.map { LauncherItem(id: p.id, name: p.name ?? $0.name, destination: .web(path: p.path)) }
        }
    }

    /// The phones' tabs after Home and Files: every web place but the
    /// Library. Five tabs fit the smallest iPhone; a sixth would put the
    /// last two under the system's More, so the Library is one tap from
    /// Home and from Files instead (libraryPlace).
    public static func phoneTabs(_ account: Account) -> [LauncherItem] {
        webPlaces(account).filter { $0.id != library }
    }

    /// The Library, when the account has it (phones: Home's and Files'
    /// way to it).
    public static func libraryPlace(_ account: Account) -> LauncherItem? {
        webPlaces(account).first { $0.id == library }
    }

    /// Whether the account has Notes (New's "New note").
    public static func hasNotes(_ account: Account) -> Bool {
        webPlaces(account).contains { $0.id == "notes" }
    }
}
