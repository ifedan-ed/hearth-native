// Links to routes.

import Foundation
import Testing
@testable import HearthKit

struct LinkTests {
    let router = LinkRouter(origin: URL(string: "https://hearth.test")!)

    func route(_ s: String) -> LinkRoute? { router.route(URL(string: s)!) }

    /// A page in the app leads to pages, addresses and numbers; nothing
    /// that installs an app or opens another one.
    @Test func pagesInTheAppOpenNoOtherSchemes() {
        for ok in ["https://hearth.test/x", "HTTP://a.test", "about:blank", "blob:https://hearth.test/1", "mailto:a@b.test", "tel:123"] {
            #expect(WebLinks.allows(URL(string: ok)!), "\(ok)")
        }
        for no in ["itms-services://?action=download-manifest", "itms-apps://x", "hearthtalk:///talk", "file:///etc/hosts"] {
            #expect(!WebLinks.allows(URL(string: no)!), "\(no)")
        }
    }

    /// Hearth's Download answers with a file to keep, whatever its type.
    @Test func whatHearthSendsToKeepIsDownloaded() {
        #expect(WebLinks.downloads(disposition: "attachment; filename=\"Plan.pdf\"", shown: true))
        #expect(WebLinks.downloads(disposition: "ATTACHMENT", shown: true))
        #expect(WebLinks.downloads(disposition: nil, shown: false))
        #expect(!WebLinks.downloads(disposition: "inline; filename=\"Plan.pdf\"", shown: true))
        #expect(!WebLinks.downloads(disposition: nil, shown: true))
    }

    @Test func pullToRefreshAndBackGuardTheSameDocuments() {
        #expect(LinkRouter.mayHostOffice("/office/7"))
        #expect(LinkRouter.mayHostOffice("/s/share"))
        #expect(!LinkRouter.mayHostOffice("/files/recent"))
        #expect(!LinkRouter.mayHostOffice("/spaces"))
    }

    @Test func selectedDocumentsKeepTheirOwnSignedInPage() throws {
        let here = "https://hearth.test"
        let query = "?path=%2FPublic%20files&file=R%26D%20%2B%2050%25.PDF&expectedFileId=45&expectedEtag=a%2Bb%23v#page=2"
        let library = "/spaces/studio-2/libraries/8" + query
        for next in ["/files/spaces", "/files/id/45?view=1#notes"] {
            #expect(route(here + next) == .webScreen(next))
            #expect(route("hearth://" + next) == .webScreen(next))
        }
        for next in ["/spaces", library] {
            let url = try #require(URL(string: here + next))
            #expect(router.route(url, fromApp: true) == .webScreen(next))
            #expect(router.route(url) == nil)
        }
        for origin in ["https://elsewhere.test", "https://hearth.test:8443", "hearth://elsewhere.test"] {
            let url = try #require(URL(string: origin + library))
            #expect(router.route(url, fromApp: true) == nil)
        }
        #expect(route(here + "/files/all/spaces") == .folder("/spaces"))
        #expect(route(here + "/files/all/id/45") == .folder("/id/45"))
        #expect(route(here + "/reader/45") == .book(45))
    }

    @Test func onlyDocumentRoutesAreAccepted() throws {
        for path in [
            "/spaces/a/libraries/0", "/spaces/a/libraries/99/doc", "/spaces/%2e%2e/libraries/8",
            "/spaces/a%2Fb/libraries/8", "/spaces/a/libraries/+1", "/spaces/a/libraries/9223372036854775808",
            "/files/id/no", "/files/id/-2", "/files/id/3/extra", "/files/spaces/other",
            "/p/s/public/-/files/1/book.pdf?view=1", "/pdf/x", "/office/45", "/sign/abc",
        ] {
            let url = try #require(URL(string: "https://hearth.test" + path))
            #expect(router.route(url, fromApp: true) == nil, "\(path)")
        }
    }

    @Test func filesAddresses() {
        #expect(route("https://hearth.test/files") == .folder("/"))
        #expect(route("https://hearth.test/files/all") == .folder("/"))
        #expect(route("https://hearth.test/files/all/Documents/Letters") == .folder("/Documents/Letters"))
        #expect(route("https://HEARTH.test/files/all/My%20files/Caf%C3%A9") == .folder("/My files/Café"))
        #expect(route("https://hearth.test/files/recent") == .webScreen("/files/recent"))
        #expect(route("https://hearth.test/files/a-later-view") == .folder("/"))
        #expect(route("hearth:///files/all/Documents") == .folder("/Documents"))
    }

    /// Every kind of notification Hearth makes (internal/notifications),
    /// with each form of link it carries: none falls to the top of Files
    /// or to a browser that may not be signed in. Nil is another app's:
    /// Talk's meeting, the phone's mail. Android's LinkRouterTest has the
    /// same table.
    @Test func everyNotificationHasItsPlace() throws {
        func place(_ link: String) throws -> LinkRoute? { router.route(try #require(router.webAddress(link)), fromApp: true) }
        for (kind, link) in [
            ("security", "/settings/security"), ("team", "/teams/4"), ("share", "/files/shared"), ("share", "/files/shared/by-you"),
            ("share", "/notes/shared/7"), ("calendar", "/calendar"), ("calendar", "/appointments/bookings?booking=5"),
            ("calendar", "/appointments/polls/3"), ("calendar", "/settings/meetings"), ("server", "/admin/scan#f3"),
            ("server", "/settings/backups"), ("deck", "/deck/board/3"), ("deck", "/deck/board/3/card/9"), ("files", "/pdf/45"),
            ("tasks", "/tasks/t/3/a%20b.ics"), ("mention", "/spaces/studio/pages/4"), ("mention", "/spaces/studio/wiki/4"),
            ("forms", "/forms/3/answers"), ("spaces", "/spaces/approvals"), ("spaces", "/spaces/studio/lists/2?item=8"),
        ] {
            #expect(try place(link) == .webScreen(link), "\(kind)")
        }
        #expect(try place("/files/id/45") == .item(45))
        #expect(route("https://hearth.test/files/id/45") == .item(45))
        #expect(try place("/files") == .folder("/"))
        #expect(try place("/talk/r/3?thread=4") == .talk("/talk/r/3?thread=4"))
        for other in ["/mail", "/mail?open=3%3AM1a", "/meet/abc", "/join/abc"] { #expect(try place(other) == nil, "\(other)") }
        #expect(router.webAddress("") == nil, "a group's notification has no link")
        // From outside the app those areas stay the browser's.
        for area in ["/admin/scan", "/settings/security", "/deck/board/3", "/pdf/45"] {
            #expect(route("https://hearth.test" + area) == nil, "\(area)")
        }
    }

    @Test func publicLinksAreHearthsOwnPage() {
        #expect(route("https://hearth.test/s/abc123") == .publicLink(URL(string: "https://hearth.test/s/abc123")!))
        #expect(route("hearth:///s/abc123") == .publicLink(URL(string: "https://hearth.test/s/abc123")!))
        #expect(route("https://hearth.test/s/") == nil)
    }

    @Test func signInLinkWhole() {
        let link = "https://hearth.test/app/signin/code#a=ada%40example.test&c=123456&s=st"
        #expect(route(link) == .signInLink(URL(string: link)!))
        #expect(route("https://hearth.test/app/signin/other") == nil)
    }

    @Test func screensByPath() {
        // The Library and the reader are native; the highlights hub is not.
        #expect(route("https://hearth.test/files/library") == .library)
        #expect(route("hearth:///files/library") == .library)
        #expect(route("https://hearth.test/files/library/highlights") == .webScreen("/files/library/highlights"))
        #expect(route("https://hearth.test/reader/60") == .book(60))
        #expect(route("https://hearth.test/reader/60?at=3") == .book(60))
        #expect(route("hearth:///reader/61") == .book(61))
        #expect(route("https://hearth.test/reader") == .library)
        #expect(route("https://hearth.test/reader/abc") == .library)
        // Talk is Hearth Talk's: handed to that app, never a screen here.
        #expect(route("https://hearth.test/talk/r/42?m=7") == .talk("/talk/r/42?m=7"))
        #expect(LinkRouter.talkAppURL("/talk/r/42")?.absoluteString == "hearthtalk:///talk/r/42")
        #expect(LinkRouter(origin: URL(string: "https://hearth.test")!).talkOnTheWeb("/talk/r/42")?.absoluteString == "https://hearth.test/talk/r/42")
        // A meeting is Hearth Talk's, or the browser's without it: the
        // app hands the address to the system.
        #expect(route("https://hearth.test/meet/abc") == nil)
        // Mail is the phone's own app: its links are the browser's.
        #expect(route("https://hearth.test/mail?open=1:abc") == nil)
        #expect(route("https://hearth.test/calendar/week/2026-11-28") == .webScreen("/calendar/week/2026-11-28"))
    }

    @Test func theSystemsActionsAreTheAppsSchemeOnly() {
        #expect(route("hearth:///file/Documents/Report.pdf") == .file("/Documents/Report.pdf"))
        #expect(route("hearth:///search?q=annual%20report") == .search("annual report"))
        #expect(route("hearth:///search") == .search(""))
        #expect(route("hearth:///scan") == .scan)
        #expect(route("hearth:///upload/files") == .upload(photos: false))
        #expect(route("hearth:///upload/photos") == .upload(photos: true))
        #expect(route("hearth:///upload") == nil && route("hearth:///upload/else") == nil)
        #expect(route("hearth:///file") == nil)
        // No pages of Hearth's: an https link never reaches them.
        #expect(route("https://hearth.test/file/Documents/Report.pdf") == nil)
        #expect(route("https://hearth.test/search?q=a") == nil)
        #expect(route("https://hearth.test/scan") == nil)
        #expect(route("https://hearth.test/upload/files") == nil)
    }

    @Test func aLinkToAFileOrFolderReadsBackAsItsRoute() {
        let odd = "/My files/Café 100% #1?.pdf"
        #expect(LinkRouter.link(to: odd, isDir: false).flatMap(router.route) == .file(odd))
        #expect(LinkRouter.link(to: "/My files/Café", isDir: true).flatMap(router.route) == .folder("/My files/Café"))
        #expect(LinkRouter.link(to: "/a.txt", isDir: false)?.scheme == "hearth")
    }

    @Test func webAddresses() {
        #expect(router.webAddress("/mail?open=1:abc")?.absoluteString == "https://hearth.test/mail?open=1:abc")
    }

    @Test func othersAreNotOpened() {
        #expect(route("https://elsewhere.test/files/all/a") == nil)
        #expect(route("http://hearth.test/files") == nil)
        #expect(route("https://hearth.test:8443/files") == nil)
        #expect(route("https://hearth.test/admin") == nil)
        #expect(route("https://hearth.test/signin/code") == nil)
        #expect(route("https://hearth.test/api/v1/files/list") == nil)
    }

    /// A path that climbs, stays or carries a backslash, however encoded,
    /// is no link of the app's: nothing later resolves it to another page.
    @Test func pathsThatClimbAreNotTheApps() {
        for path in [
            "/files/all/../x", "/calendar/../api/v1/admin", "/calendar/%2e%2e/admin", "/calendar/%2E%2E/admin",
            "/calendar/./week", "/talk/..", "/files/library/..%5Cx", "/s/..", "/reader/a%5C..%5Cb",
        ] {
            #expect(route("https://hearth.test" + path) == nil, "\(path)")
            #expect(route("hearth://" + path) == nil, "hearth: \(path)")
        }
        // A name with dots in it is a name.
        #expect(route("https://hearth.test/files/all/a..b/...") == .folder("/a..b/..."))
    }

    /// The web screen's path starts with one slash: "//host" would be
    /// another site's address to whatever read it.
    @Test func aWebPathIsMadeAgainFromItsNames() {
        #expect(route("https://hearth.test//calendar//evil.test/") == .webScreen("/calendar/evil.test"))
        #expect(route("hearth:////calendar//evil.test") == .webScreen("/calendar/evil.test"))
        #expect(route("https://hearth.test/talk//r/42?m=7") == .talk("/talk/r/42?m=7"))
    }

    /// Hearth is its origin, not its host: what the signed-in web views
    /// keep (the same host over http or on another port is elsewhere).
    @Test func hearthIsItsOrigin() throws {
        func holds(_ s: String) throws -> Bool { router.holds(try #require(URL(string: s))) }
        #expect(try holds("https://hearth.test/mail"))
        #expect(try holds("https://HEARTH.test:443/x"))
        #expect(try !holds("http://hearth.test/mail"))
        #expect(try !holds("https://hearth.test:8443/mail"))
        #expect(try !holds("https://elsewhere.test/"))
        #expect(try !holds("file:///etc/hosts"))
        let standin = LinkRouter(origin: try #require(URL(string: "http://127.0.0.1:18990")))
        #expect(standin.holds(try #require(URL(string: "http://127.0.0.1:18990/calendar"))))
        #expect(!standin.holds(try #require(URL(string: "http://127.0.0.1:18991/calendar"))))
    }

    @Test func folderChain() {
        #expect(LinkRoute.chain("/") == [])
        #expect(LinkRoute.chain("/a/b") == ["/a", "/a/b"])
    }
}
