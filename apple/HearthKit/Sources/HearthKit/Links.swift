// Hearth's links opened in the app, from a universal link (https on
// Hearth's own host, claimed by the server's apple-app-site-association:
// /s/*, /files, /files/*, /talk, /calendar, /reader and below them,
// /app/signin/*; never /api, /dav, /admin, /signin, /connect) or the app's own
// "hearth:" scheme with the same path (hearth:///files/all/Docs), which
// the simulators and tests use (universal links need the AASA verified).
// The app's scheme alone also names what the system's search and quick
// actions open (Spotlight's results, the App Shortcuts): a file
// (hearth:///file/Docs/a.pdf), Files' search (hearth:///search?q=words)
// the scan (hearth:///scan) and the upload pickers
// (hearth:///upload/files, /upload/photos). These are no pages of Hearth's, so an
// https link never reaches them.

import Foundation

/// Where a link takes the app.
public enum LinkRoute: Equatable, Sendable {
    /// A folder of Files, by its path in the person's tree ("/" the top).
    case folder(String)
    /// The file or folder of Files with this number (/files/id/<id>: a
    /// notification's, a Copilot card's): opened over its folder.
    case item(Int64)
    /// A public link's page (/s/<token>) on Hearth, shown in a web view:
    /// it needs no sign-in.
    case publicLink(URL)
    /// The emailed sign-in link (/app/signin/code#a=..&c=..&s=..), whole:
    /// the core reads it (sign_in_link).
    case signInLink(URL)
    /// The Library's shelf (/files/library, /reader).
    case library
    /// A book in the reader (/reader/<file id>), by its file id.
    case book(Int64)
    /// A screen of Hearth's that is not native yet (/calendar and below,
    /// the Library's highlights): its path and query, opened as a web
    /// screen (the web ticket's seam).
    case webScreen(String)
    /// A Talk link (/talk and below): Talk is an app of its own, Hearth
    /// Talk (Maintainer, 2026-12-03), never a screen of this one. Its path and
    /// query, handed to Hearth Talk (its "hearthtalk:" scheme), or "Get
    /// Hearth Talk" when it is not installed.
    case talk(String)
    /// A file of Files, by its path: opened as a tap on its row opens it
    /// (a result of the system's search, Open Recent File).
    case file(String)
    /// Files' search with a phrase (Search Hearth).
    case search(String)
    /// The document scan, into the top folder (Scan Document).
    case scan
    /// The picker of files, or of photos and videos, uploading into the
    /// top folder (the Home Screen's menu, HomeMenu).
    case upload(photos: Bool)
    /// A new note, or a Quick Note (New Note, Quick Note, the widget's
    /// button).
    case newNote(quick: Bool)
    /// A note there is, by id (a result of the system's search).
    case note(String)

    /// The folders a folder route opens, top first: "/a/b" is ["/a", "/a/b"]
    /// (the navigation stack above the top of Files).
    public static func chain(_ path: String) -> [String] {
        var out: [String] = []
        var current = ""
        for part in path.split(separator: "/") {
            current += "/" + part
            out.append(current)
        }
        return out
    }
}

/// Reads links against Hearth's address.
public struct LinkRouter: Sendable {
    /// The app's own scheme.
    public static let scheme = "hearth"

    /// A public link can open Office without changing its address.
    /// Back and pull to refresh must protect the same pages.
    public static func mayHostOffice(_ path: String) -> Bool {
        path.hasPrefix("/office/") || path.hasPrefix("/s/")
    }

    /// Hearth's address (the web places build their own pages from it).
    public let origin: URL

    /// `origin`: Hearth's address, the app's one setting (HearthOrigin).
    public init(origin: URL) {
        self.origin = origin
    }

    /// The route of `url`, or nil when it is not a link the app opens (an
    /// other host, or a path the app has no screen for). Nil too for a
    /// path with a "." or ".." name or a backslash, however encoded: no
    /// page of Hearth's has one, and such a path would name another page
    /// to whatever resolved it later (the web ticket's "next").
    public func route(_ url: URL) -> LinkRoute? {
        route(url, fromApp: false)
    }

    /// Files' views that are the web's (its modules/files.ts).
    private static let views: Set = ["shared", "recent", "favourites", "tags", "activity", "trash"]
    /// The areas a notification or a Copilot card may name.
    private static let areas: Set = ["admin", "appointments", "contacts", "deck", "forms", "notes", "references", "settings",
                                     "tables", "tasks", "teams"]
    private static let spaceParts: Set = ["libraries", "lists", "pages", "wiki"]

    /// A notification or a source in the app can also open the areas above
    /// and a Spaces page, signed in. Their public web addresses stay
    /// outside the universal link list.
    func route(_ url: URL, fromApp: Bool) -> LinkRoute? {
        guard let (rawPath, query, fragment) = appPath(url) else { return nil }
        let parts = rawPath.split(separator: "/", omittingEmptySubsequences: true).map(String.init)
        guard !parts.contains(where: { Self.odd($0.removingPercentEncoding ?? $0) }) else { return nil }
        // The path made again from its names: one slash first and no
        // empty name ("//host/..." would read as another site's address).
        let path = "/" + parts.joined(separator: "/")
        let next = path + (query.map { "?" + $0 } ?? "")
        let web = LinkRoute.webScreen(next)
        // The library checks the selected file and review version. Keep
        // its query and any page anchor exactly as Hearth made them.
        let document = LinkRoute.webScreen(next + (fragment.map { "#" + $0 } ?? ""))
        // The app's own actions: its scheme only.
        let own = url.scheme == Self.scheme
        switch parts.first {
        case "file" where own && parts.count > 1:
            return .file("/" + parts.dropFirst().map { $0.removingPercentEncoding ?? $0 }.joined(separator: "/"))
        case "search" where own && parts.count == 1:
            let items = URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems
            return .search(items?.first { $0.name == "q" }?.value ?? "")
        case "scan" where own && parts.count == 1:
            return .scan
        case "upload" where own && parts.count == 2 && (parts[1] == "files" || parts[1] == "photos"):
            return .upload(photos: parts[1] == "photos")
        case "files" where parts.count > 1 && parts[1] == "library":
            // The shelf is native; the highlights hub below it is not yet.
            return parts.count == 2 ? .library : web
        case "files" where parts.count > 1 && (parts[1] == "spaces" || parts[1] == "id"):
            guard !own || (url.host ?? "").isEmpty else { return nil }
            if parts[1] == "spaces" { return parts.count == 2 ? document : nil }
            guard parts.count == 3, Self.validId(parts[2]), let id = Int64(parts[2]) else { return nil }
            return query == nil && fragment == nil ? .item(id) : document
        case "files" where parts.count > 1 && Self.views.contains(parts[1]):
            return document
        case "pdf" where fromApp && !own:
            return parts.count == 2 && Self.validId(parts[1]) ? document : nil
        case let area? where fromApp && !own && Self.areas.contains(area):
            return document
        case "spaces" where fromApp && !own:
            if parts.count == 1 || parts == ["spaces", "approvals"] { return document }
            guard parts.count == 4, Self.spaceParts.contains(parts[2]), Self.validId(parts[3]),
                  parts[1].range(of: "^[a-z0-9]+(-[a-z0-9]+)*$", options: .regularExpression) != nil
            else { return nil }
            return document
        case "files":
            // /files and /files/all/<path> are the folder tree (the web's
            // routeOf); anything newer than this build opens the top.
            guard parts.count > 1, parts[1] == "all" else { return .folder("/") }
            let names = parts.dropFirst(2).map { $0.removingPercentEncoding ?? $0 }
            return .folder(names.isEmpty ? "/" : "/" + names.joined(separator: "/"))
        case "s" where parts.count == 2:
            // The page is always Hearth's own, whatever the link's form.
            return .publicLink(origin.appending(path: "s").appending(path: parts[1]))
        case "app" where parts.count == 3 && parts[1] == "signin" && parts[2] == "code":
            return .signInLink(url)
        // Mail is the phone's own app (2026-12-01): a /mail link is the
        // browser's (nil: the app hands it on).
        case "talk":
            return .talk(next)
        case "reader":
            // /reader/<id> (the web's reader route, a file id); /reader
            // alone, or anything else under it, the shelf.
            if parts.count >= 2, let id = Int64(parts[1]) { return .book(id) }
            return .library
        case "calendar":
            return web
        default:
            return nil
        }
    }

    /// The app's own link to a file or folder of Files at `path`: what a
    /// result of the system's search carries, read back by ``route(_:)``
    /// (a file opens; a folder is shown in Files).
    public static func link(to path: String, isDir: Bool) -> URL? {
        // Each name escaped as a path's part ("?", "#" and "%" among them);
        // the slashes between them stay.
        guard let escaped = path.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) else { return nil }
        return URL(string: scheme + "://" + (isDir ? "/files/all" : "/file") + escaped)
    }

    /// A name no path of Hearth's has: one that climbs or stays ("..",
    /// "."), or carries a backslash (a slash to some readers).
    private static func odd(_ name: String) -> Bool {
        name == "." || name == ".." || name.contains("\\")
    }

    /// Whether `url` is on Hearth itself: the origin's scheme, host and
    /// port together (a port not written is the scheme's own). The
    /// signed-in web views keep to this. The host alone is not Hearth:
    /// an http page or another port on the same machine is another site.
    public func holds(_ url: URL) -> Bool {
        guard let scheme = url.scheme?.lowercased(), let host = url.host?.lowercased(),
              let mine = origin.scheme?.lowercased(), let myHost = origin.host?.lowercased()
        else { return false }
        return scheme == mine && host == myHost && Self.port(url, scheme) == Self.port(origin, mine)
    }

    private static func port(_ url: URL, _ scheme: String) -> Int {
        url.port ?? (scheme == "https" ? 443 : 80)
    }

    /// Hearth Talk's own address for a Talk path ("hearthtalk:///talk/r/42"):
    /// the app opens there, at that chat when it reads the path.
    public static func talkAppURL(_ pathAndQuery: String) -> URL? {
        URL(string: "hearthtalk://" + pathAndQuery)
    }

    /// A Talk place (LinkRoute.talk's path) on the web, for a phone
    /// without Hearth Talk.
    public func talkOnTheWeb(_ path: String) -> URL? { URL(string: path, relativeTo: origin)?.absoluteURL }

    /// The address on Hearth of a web screen's path and query; nil for a
    /// notification with no link.
    public func webAddress(_ pathAndQuery: String) -> URL? {
        pathAndQuery.isEmpty ? nil : URL(string: pathAndQuery, relativeTo: origin)?.absoluteURL
    }

    private static func validId(_ part: String) -> Bool {
        part.utf8.allSatisfy { (48...57).contains($0) } && (Int64(part) ?? 0) > 0
    }

    /// The path, query and fragment of a link to Hearth: https (or the origin's own scheme) on
    /// Hearth's host and port, or the app's scheme; still percent-encoded
    /// (each name is decoded on its own).
    private func appPath(_ url: URL) -> (String, String?, String?)? {
        guard let c = URLComponents(url: url, resolvingAgainstBaseURL: false) else { return nil }
        guard c.scheme == Self.scheme || holds(url) else { return nil }
        return (c.percentEncodedPath, c.percentEncodedQuery, c.percentEncodedFragment)
    }
}

/// What a page of Hearth's may lead to from inside the app: pages, a
/// page's own data, and a person's address or number. Every other scheme
/// is the system's or another app's, and is refused.
public enum WebLinks {
    private static let schemes: Set<String> = ["http", "https", "about", "blob", "data", "mailto", "tel", "sms", "facetime"]

    /// Whether an answer is a file to keep and not a page to show: Hearth
    /// says so (Content-Disposition), or the web view cannot show it.
    public static func downloads(disposition: String?, shown: Bool) -> Bool {
        !shown || disposition?.lowercased().hasPrefix("attachment") == true
    }

    public static func allows(_ url: URL) -> Bool { url.scheme.map { schemes.contains($0.lowercased()) } ?? false }
}
