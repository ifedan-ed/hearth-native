package com.danvics.hearth.links

import org.junit.Assert.assertEquals
import org.junit.Test

/** What stays in a signed-in web view: Hearth's own origin, not its host. */
class WebOriginTest {
    private val hearth = WebOrigin("https://hearth.example")

    @Test
    fun hearthsOwnPagesStay() {
        assertEquals(WebStep.STAY, hearth.step("https", "hearth.example", -1))
        assertEquals(WebStep.STAY, hearth.step("HTTPS", "Hearth.Example", 443))
        // Any address on Hearth gives its origin (a share's page).
        assertEquals(WebStep.STAY, WebOrigin("https://hearth.example/s/AbC").step("https", "hearth.example", -1))
    }

    /** The same host over http or on another port is another site: the
     *  system's browser has it, without the app's session. */
    @Test
    fun theSameHostOtherwiseIsElsewhere() {
        assertEquals(WebStep.SYSTEM, hearth.step("http", "hearth.example", -1))
        assertEquals(WebStep.SYSTEM, hearth.step("https", "hearth.example", 8443))
        assertEquals(WebStep.SYSTEM, hearth.step("https", "other.example", -1))
        assertEquals(WebStep.SYSTEM, hearth.step("mailto", null, -1))
        assertEquals(WebStep.SYSTEM, hearth.step("tel", null, -1))
    }

    /** A page cannot send the app to a file or to another app's scheme. */
    @Test
    fun otherSchemesGoNowhere() {
        for (scheme in listOf("file", "content", "intent", "javascript", "market", null)) {
            assertEquals(scheme, WebStep.NOWHERE, hearth.step(scheme, null, -1))
        }
        assertEquals(WebStep.NOWHERE, hearth.step("file", "hearth.example", -1))
    }

    @Test
    fun theStandInsAddress() {
        val t = WebOrigin("http://127.0.0.1:18990")
        assertEquals(WebStep.STAY, t.step("http", "127.0.0.1", 18990))
        assertEquals(WebStep.SYSTEM, t.step("http", "127.0.0.1", 18991))
    }
}
