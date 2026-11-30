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
