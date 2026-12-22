package com.danvics.hearth.signin

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** The sign-in's Server field: what is typed, as the origin the core is made with. */
class ServerAddressTest {
    @Test fun typedAddressesBecomeOrigins() {
        assertEquals("https://hearth.example.org", ServerAddress.origin("hearth.example.org"))
        assertEquals("https://hearth.example.org", ServerAddress.origin("  Hearth.Example.org/ "))
        assertEquals("https://hearth.example.org", ServerAddress.origin("https://hearth.example.org/files/all?x=1"))
        assertEquals("http://192.168.1.20:8080", ServerAddress.origin("http://192.168.1.20:8080"))
        assertEquals("https://localhost:3000", ServerAddress.origin("localhost:3000"))
    }

    @Test fun whatIsNoAddressIsRefused() {
        assertNull(ServerAddress.origin(""))
        assertNull(ServerAddress.origin("hearth"))
        assertNull(ServerAddress.origin("ftp://hearth.example.org"))
        assertNull(ServerAddress.origin("my hearth.org"))
    }

    @Test fun theFieldShowsTheAddressWithoutHttps() {
        assertEquals("hearth.example.org", ServerAddress.shown("https://hearth.example.org"))
        assertEquals("http://10.0.0.2:8080", ServerAddress.shown("http://10.0.0.2:8080"))
    }

    @Test fun eachServerHasItsOwnFolder() {
        val builtIn = "https://hearth.example.net"
        assertEquals("core", ServerAddress.folder(builtIn, builtIn, "core"))
        assertEquals("core-hearth.example.org", ServerAddress.folder("https://hearth.example.org", builtIn, "core"))
        assertEquals("core-http---10.0.0.2-8080", ServerAddress.folder("http://10.0.0.2:8080", builtIn, "core"))
    }
}

/** Whether an address is a Hearth, asked of the stand-in. */
class ServerCheckTest {
    @Test fun theStandinIsAHearth() {
        com.danvics.hearth.StandIn().use { s ->
            assertEquals(ServerCheck.Answer.HEARTH, ServerCheck.check(s.origin))
            // Its plain page for any other path: something answers, not a Hearth.
            assertEquals(ServerCheck.Answer.NOT_HEARTH, ServerCheck.check(s.origin + "/somewhere"))
        }
    }

    @Test fun nothingListeningIsUnreachable() {
        assertEquals(ServerCheck.Answer.UNREACHABLE, ServerCheck.check("http://127.0.0.1:1"))
        assertEquals(ServerCheck.Offers(signup = false, web = null), ServerCheck.offers("http://127.0.0.1:1"))
    }

    // Create account is linked only where Hearth's answer says sign-ups are on.
    @Test fun signupIsReadFromTheAnswer() {
        assertEquals(true, ServerCheck.signupInAnswer("""{"api":3,"minBuild":{},"signup":true}"""))
        assertEquals(true, ServerCheck.signupInAnswer("""{"signup" : true}"""))
        assertEquals(false, ServerCheck.signupInAnswer("""{"api":3,"minBuild":{},"signup":false}"""))
        assertEquals(false, ServerCheck.signupInAnswer("""{"api":3,"minBuild":{}}"""))
        assertEquals("https://hearth.example.org/?signup", ServerCheck.createAccount("https://hearth.example.org"))
    }

    // The server's own sign-in page: offered by one that says it has it.
    @Test fun webSignInIsReadFromTheAnswer() {
        assertEquals(WebSignIn(true, null), ServerCheck.webSignInInAnswer("""{"api":1,"signup":false,"webSignin":{"passkeys":true}}"""))
        assertEquals(WebSignIn(false, "A \"B\" & {C}"), ServerCheck.webSignInInAnswer("""{"webSignin":{"passkeys":false,"sso":"A \"B\" \u0026 {C}"}}"""))
        assertNull(ServerCheck.webSignInInAnswer("""{"api":1,"minBuild":{},"signup":true}"""))
        com.danvics.hearth.StandIn().use { s ->
            assertEquals(WebSignIn(true, null), ServerCheck.offers(s.origin).web)
            s.post("/standin/web-signin", """{"on":true,"sso":"Acme"}""")
            assertEquals("Acme", ServerCheck.offers(s.origin).web?.sso)
            s.post("/standin/web-signin", """{"on":false}""")
            assertNull(ServerCheck.offers(s.origin).web)
        }
    }

    // A passkey belongs to a host name, and Android looks for the file on
    // its port 443, whatever port the server is on.
    @Test fun whereAServersAssetLinksAre() {
        assertEquals("https://hearth.example.org/.well-known/assetlinks.json", AssetLinks.fileFor("https://hearth.example.org"))
        assertEquals("https://files.home.example.org/.well-known/assetlinks.json", AssetLinks.fileFor("https://files.home.example.org:8443"))
        assertNull(AssetLinks.fileFor("http://hearth.example.org"))
        assertNull(AssetLinks.fileFor("https://192.0.2.4"))
        assertNull(AssetLinks.fileFor("https://[2001:db8::1]:8443"))
    }
}
