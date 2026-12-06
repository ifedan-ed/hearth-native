package com.danvics.hearth.talk

import com.danvics.hearth.signin.Handoff
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Hearth hands a sign-in only to an app on its own server. */
class HandoffServerTest {
    @Test fun the_same_origin_is_the_same_server() {
        assertTrue(Handoff.sameServer("https://hearth.example", "https://hearth.example"))
        assertTrue(Handoff.sameServer("https://Hearth.Example/", "https://hearth.example"))
    }

    @Test fun another_host_port_or_scheme_is_another_server() {
        assertFalse(Handoff.sameServer("https://other.example", "https://hearth.example"))
        assertFalse(Handoff.sameServer("https://hearth.example:8443", "https://hearth.example"))
        assertFalse(Handoff.sameServer("http://hearth.example", "https://hearth.example"))
    }

    @Test fun no_server_given_is_no_server() {
        assertFalse(Handoff.sameServer(null, "https://hearth.example"))
        assertFalse(Handoff.sameServer("", ""))
        assertFalse(Handoff.sameServer(null, null))
    }
}
