package com.danvics.hearth.links

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class LinkRouterTest {
    private val r = LinkRouter("https://hearth.example")

    @Test
    fun outsideLinksWaitForTheDocumentAndStayWithTheSession() {
        val links = LinkModel()
        val share = LinkRoute.Share("https://hearth.example/s/example")
        links.offer(share)
        val visitor = links.holdDocument()
        assertFalse(links.leaving.value)
        links.offer(LinkRoute.Files("/Documents"))
        val latest = LinkRoute.Web("/calendar")
        links.offer(latest)
        // The document is asked to close, once for the links waiting.
        assertTrue(links.leaving.value)
        links.leaveTaken()
        assertFalse(links.leaving.value)
        assertEquals(share, links.route.value)
        links.done(share)
        assertNull(links.route.value)
        links.releaseDocument(visitor, sameSession = true)
        assertEquals(latest, links.route.value)
        links.done(latest)

        val signedIn = links.holdDocument()
        links.offer(share)
        links.releaseDocument(visitor, sameSession = true)
        assertNull(links.route.value)
        assertTrue(links.leaving.value)
        links.releaseDocument(signedIn, sameSession = false)
        assertNull(links.route.value)
        assertFalse(links.leaving.value)
        links.offer(latest)
        assertEquals(latest, links.route.value)
    }

    @Test
    fun filesLinksAsTheWebMakesThem() {
        assertEquals(LinkRoute.Files("/"), r.route("https://hearth.example/files"))
        assertEquals(LinkRoute.Files("/"), r.route("https://hearth.example/files/all"))
        assertEquals(LinkRoute.Files("/"), r.route("https://hearth.example/files/all/"))
        assertEquals(LinkRoute.Files("/Documents/Letters"), r.route("https://hearth.example/files/all/Documents/Letters"))
        assertEquals(LinkRoute.Files("/Budget 2026.xlsx"), r.route("https://hearth.example/files/all/Budget%202026.xlsx"))
        assertEquals(LinkRoute.Files("/a+b/Zoë"), r.route("https://hearth.example/files/all/a+b/Zo%C3%AB"))
        assertEquals(LinkRoute.Files("/a%2Fb"), r.route("https://hearth.example/files/all/a%252Fb"))
    }

    /** A path that climbs, stays or carries a backslash, however encoded,
     *  is no link of the app's: nothing later resolves it to another page. */
    @Test
    fun pathsThatClimbAreNotTheApps() {
        for (p in listOf(
            "/files/all/../x", "/calendar/../api/v1/admin", "/calendar/%2e%2e/admin", "/calendar/%2E%2E/admin",
            "/calendar/./week", "/talk/..", "/files/library/..%5Cx", "/s/../admin", "/calendar/a%5C..%5Cb",
        )) {
            assertNull(p, r.route("https://hearth.example$p"))
        }
        // A name with dots in it is a name.
        assertEquals(LinkRoute.Files("/a..b/..."), r.route("https://hearth.example/files/all/a..b/..."))
    }

    /** The web screen's path starts with one slash: "//host" would be
     *  another site's address to whatever read it. */
    @Test
    fun aWebPathIsMadeAgainFromItsNames() {
        assertEquals(LinkRoute.Web("/calendar/evil.example"), r.route("https://hearth.example//calendar//evil.example/"))
        assertEquals(LinkRoute.Talk("/talk/r/42?m=7"), r.route("https://hearth.example/talk//r/42?m=7"))
    }

    /** A meeting has no place here: Hearth Talk's, or the browser's. */
    @Test
    fun aMeetingIsTalksOrTheBrowsers() {
        assertNull(r.routeOfPath("/meet/abc"))
        assertEquals("https://hearth.example/meet/abc", r.address("/meet/abc"))
        assertEquals(true, OutsideLinks.isMeeting(r.address("/meet/abc")))
        for (p in listOf("/mail", "/meet", "/meeting/abc", "/mail?next=/meet/abc")) {
            assertEquals(p, false, OutsideLinks.isMeeting(r.address(p)))
        }
    }

    @Test
    fun selectedDocumentsKeepTheirOwnSignedInPage() {
        val here = "https://hearth.example"
        val query = "?path=%2FPublic%20files&file=R%26D%20%2B%2050%25.PDF&expectedFileId=45&expectedEtag=a%2Bb%23v#page=2"
        val library = "/spaces/studio-2/libraries/8$query"
        for (next in listOf("/files/spaces", "/files/id/45?view=1#notes")) {
            assertEquals(LinkRoute.Web(next), r.route(here + next))
        }
        assertEquals(LinkRoute.Web("/spaces"), r.routeOfPath("/spaces"))
        assertEquals(LinkRoute.Web(library), r.routeOfPath(library))
        assertEquals(LinkRoute.Web(library), r.route(here + library, fromApp = true))
        assertNull(r.route(here + library))
        assertNull(r.route("https://elsewhere.example$library", fromApp = true))
        assertNull(r.route("https://hearth.example:8443$library", fromApp = true))
        assertEquals(LinkRoute.Files("/spaces"), r.route("$here/files/all/spaces"))
        assertEquals(LinkRoute.Files("/id/45"), r.route("$here/files/all/id/45"))
        assertEquals(LinkRoute.Book(45), r.route("$here/reader/45"))
    }

    @Test
    fun onlyDocumentRoutesAreAccepted() {
        for (path in listOf(
            "/spaces/a/libraries/0", "/spaces/a/libraries/99/doc", "/spaces/%2e%2e/libraries/8",
            "/spaces/a%2Fb/libraries/8", "/spaces/a/libraries/+1", "/spaces/a/libraries/9223372036854775808",
            "/files/id/no", "/files/id/-2", "/files/id/3/extra", "/files/spaces/other",
            "/p/s/public/-/files/1/book.pdf?view=1", "/pdf/x", "/office/45", "/sign/abc",
        )) assertNull(path, r.routeOfPath(path))
    }

    @Test
    fun otherFilesViewsAreTheirOwnPages() {
        assertEquals(LinkRoute.Web("/files/recent"), r.route("https://hearth.example/files/recent"))
        assertEquals(LinkRoute.Web("/files/favourites?x=1"), r.route("https://hearth.example/files/favourites?x=1"))
        assertEquals(LinkRoute.Files("/"), r.route("https://hearth.example/files/a-later-view"))
    }

    /** Every kind of notification Hearth makes (internal/notifications),
     *  with each form of link it carries: none falls to the top of Files
     *  or to a browser that may not be signed in. Null is another app's:
     *  Talk's meeting, the phone's mail (OutsideLinks). The iPhone's
     *  LinkTests has the same table. */
    @Test
    fun everyNotificationHasItsPlace() {
        val web = listOf(
            "security" to "/settings/security", "team" to "/teams/4", "share" to "/files/shared", "share" to "/files/shared/by-you",
            "share" to "/notes/shared/7", "calendar" to "/calendar", "calendar" to "/appointments/bookings?booking=5",
            "calendar" to "/appointments/polls/3", "calendar" to "/settings/meetings", "server" to "/admin/scan#f3",
            "server" to "/settings/backups", "deck" to "/deck/board/3", "deck" to "/deck/board/3/card/9", "files" to "/pdf/45",
            "tasks" to "/tasks/t/3/a%20b.ics", "mention" to "/spaces/studio/pages/4", "mention" to "/spaces/studio/wiki/4",
            "forms" to "/forms/3/answers", "spaces" to "/spaces/approvals", "spaces" to "/spaces/studio/lists/2?item=8",
        )
        for ((kind, link) in web) assertEquals(kind, LinkRoute.Web(link), r.routeOfPath(link))
        assertEquals(LinkRoute.Item(45), r.routeOfPath("/files/id/45"))
        assertEquals(LinkRoute.Item(45), r.route("https://hearth.example/files/id/45"))
        assertEquals(LinkRoute.Files("/"), r.routeOfPath("/files"))
        assertEquals(LinkRoute.Talk("/talk/r/3?thread=4"), r.routeOfPath("/talk/r/3?thread=4"))
        for (other in listOf("/mail", "/mail?open=3%3AM1a", "/meet/abc", "/join/abc")) assertNull(other, r.routeOfPath(other))
        // From outside the app those areas stay the browser's.
        for (area in listOf("/admin/scan", "/settings/security", "/deck/board/3", "/pdf/45")) assertNull(area, r.route("https://hearth.example$area"))
    }

    @Test
    fun shareLinksKeepTheWholeLink() {
        val link = "https://hearth.example/s/AbC123/sub?download=1"
        assertEquals(LinkRoute.Share(link), r.route(link))
        assertNull(r.route("https://hearth.example/s/"))
    }

    @Test
    fun theLibraryAndTheReaderAreNative() {
        assertEquals(LinkRoute.Library, r.route("https://hearth.example/files/library"))
        assertEquals(LinkRoute.Library, r.route("https://hearth.example/files/library/b/12"))
        assertEquals(LinkRoute.Library, r.route("https://hearth.example/reader"))
        // A book or PDF in the web's reader: the native reader.
        assertEquals(LinkRoute.Book(12), r.route("https://hearth.example/reader/12"))
        assertEquals(LinkRoute.Book(12), r.route("https://hearth.example/reader/12?at=3"))
        assertEquals(LinkRoute.Library, r.route("https://hearth.example/reader/x"))
        // Another host's reader is not this Hearth's.
        assertEquals(null, r.route("https://elsewhere.example/reader/12"))
    }

    @Test
    fun areasNotNativeYetGoToTheirWebScreens() {
        // Talk is Hearth Talk's (an app of its own): handed to it, never a web screen here.
        assertEquals(LinkRoute.Talk("/talk/r/42?m=7"), r.route("https://hearth.example/talk/r/42?m=7"))
        // Mail is the phone's own app: its links stay the browser's.
        assertNull(r.route("https://hearth.example/mail?open=3%3AM1a"))
        assertEquals(LinkRoute.Web("/calendar/week/2026-11-28"), r.route("https://hearth.example/calendar/week/2026-11-28"))
    }

    @Test
    fun signInLinksWhole() {
        val link = "https://hearth.example/app/signin/code#a=ada%40example.org&c=123456&s=xyz"
        assertEquals(LinkRoute.SignIn(link), r.route(link))
        assertNull(r.route("https://hearth.example/app/other"))
    }

    @Test
    fun browserOnlyPagesStayInTheBrowser() {
        for (p in listOf("/signin/x", "/connect/g_1", "/login", "/api/v1/auth/me", "/")) {
            assertNull(p, r.route("https://hearth.example$p"))
        }
    }

    @Test
    fun onlyThisHearth() {
        assertNull(r.route("https://other.example/files/all/Docs"))
        assertNull(r.route("http://hearth.example/files"))
        assertNull(r.route("https://hearth.example:8443/files"))
        assertEquals(LinkRoute.Files("/"), r.route("https://HEARTH.example:443/files"))
        assertNull(r.route("https://hearth.example/notes/1"))
        assertNull(r.route("not a link"))
        assertNull(r.route("mailto:someone@hearth.example"))
    }

    @Test
    fun theStandInsAddress() {
        val t = LinkRouter("http://127.0.0.1:18990")
        assertEquals(LinkRoute.Files("/Documents"), t.route("http://127.0.0.1:18990/files/all/Documents"))
        assertNull(t.route("http://127.0.0.1:18991/files/all/Documents"))
    }
}
