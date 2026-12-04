// Links to routes.

import Foundation
import Testing
@testable import HearthKit

struct LinkTests {
    let router = LinkRouter(origin: URL(string: "https://hearth.test")!)

    func route(_ s: String) -> LinkRoute? { router.route(URL(string: s)!) }

    @Test func filesAddresses() {
        #expect(route("https://hearth.test/files") == .folder("/"))
        #expect(route("https://hearth.test/files/all") == .folder("/"))
        #expect(route("https://hearth.test/files/all/Documents/Letters") == .folder("/Documents/Letters"))
        #expect(route("https://HEARTH.test/files/all/My%20files/Caf%C3%A9") == .folder("/My files/Café"))
        #expect(route("https://hearth.test/files/recent") == .folder("/"))
        #expect(route("hearth:///files/all/Documents") == .folder("/Documents"))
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
        #expect(LinkRouter(origin: URL(string: "https://hearth.test")!).getTheApps.absoluteString == "https://hearth.test/admin/apps")
        // Mail is the phone's own app: its links are the browser's.
        #expect(route("https://hearth.test/mail?open=1:abc") == nil)
        #expect(route("https://hearth.test/calendar/week/2026-11-28") == .webScreen("/calendar/week/2026-11-28"))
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

    @Test func folderChain() {
        #expect(LinkRoute.chain("/") == [])
        #expect(LinkRoute.chain("/a/b") == ["/a", "/a/b"])
    }
}
