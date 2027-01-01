// The account's apps mapped to the app's navigation (docs/design.md,
// "Navigation"): where each opens, and which are main places (the
// phones' tabs, the top of the sidebar) and which are listed under More.

import Foundation
import HearthCore

/// Where an app of the launcher opens.
public enum AppDestination: Equatable, Sendable {
    /// Native in this app.
    case files
    /// Notes, native in this app (NotesModel).
    case notes
    /// The Library, native in this app (LibraryModel; the reader).
    case library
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
/// too"; 2026-11-30: "No notes? It's important."; 2026-12-01: Mail out of
/// the app, the phone's own Mail app over ActiveSync; the Library a main
/// place; Talk an app of its own): Home and Files are native and always
/// there; Notes and the reader's Library (everyone with Files has it;
/// Hearth lists no app of its own for it) follow when the account has
/// them, both native (the Library since build 16,
/// docs/plans/native-everything.md section 3).
/// Office documents, PDFs and books open from Files; contacts, calendars
/// and tasks sync into the system's apps; the rest stays on the web.
public enum Navigation {
    /// The places after Home and Files, in the bar's order: the place, the
    /// app of Hearth's that brings it, where it opens, and its name when
    /// not that app's.
    static let order: [(id: String, needs: String, destination: AppDestination, name: String?)] = [
        ("notes", "notes", .notes, nil),
        ("reader", "files", .library, "Library"),
    ]

    /// Notes' place id.
    public static let notes = "notes"

    /// The Library's place id.
    public static let library = "reader"

    /// The account's places after Home and Files, in that order: a name
    /// for each and where it opens. Phones show them after Home and Files
    /// (five tabs at most); tablets list them in the sidebar.
    public static func places(_ account: Account) -> [LauncherItem] {
        order.compactMap { p in
            account.apps.first { $0.id == p.needs }.map { LauncherItem(id: p.id, name: p.name ?? $0.name, destination: p.destination) }
        }
    }

    /// Those of them that are Hearth's web pages (kept warm).
    public static func webPlaces(_ account: Account) -> [LauncherItem] {
        places(account).filter { if case .web = $0.destination { true } else { false } }
    }

    /// Whether the account has the Copilot on (the main places' bars lead
    /// with its button; plan section 0).
    public static func hasCopilot(_ account: Account) -> Bool {
        account.apps.contains { $0.id == "copilot" }
    }

    /// Spaces appears within Files when Hearth includes it for this account.
    public static func hasSpaces(_ account: Account) -> Bool {
        account.apps.contains { $0.id == "spaces" }
    }

    /// Whether the account has Notes (New's "New note").
    public static func hasNotes(_ account: Account) -> Bool {
        places(account).contains { $0.destination == .notes }
    }
}
