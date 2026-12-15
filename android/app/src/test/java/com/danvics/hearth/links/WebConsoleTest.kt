package com.danvics.hearth.links

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Test

/** The web console's lines reach the device's log without addresses. */
class WebConsoleTest {
    /** A share's page: its address is the share's token. */
    @Test
    fun aPagesAddressIsNotLogged() {
        val line = WebConsole.line("Something went wrong", "https://hearth.example/s/AbC123secret/sub?download=1", 14)
        assertEquals("Something went wrong", line)
    }

    @Test
    fun aScriptKeepsItsFileName() {
        assertEquals(
            "TypeError: x is undefined (index-4f2a.js:120)",
            WebConsole.line("TypeError: x is undefined", "https://hearth.example/assets/index-4f2a.js?v=3", 120),
        )
    }

    @Test
    fun addressesInTheMessageAreCutToTheirSite() {
        val line = WebConsole.line(
            "Failed to load https://hearth.example/api/v1/shares/AbC123secret/items?path=/Letters: 404, from 'blob:https://hearth.example/1b2c'",
            null,
            0,
        )
        assertEquals("Failed to load https://hearth.example 404, from 'blob:https://hearth.example'", line)
        assertFalse(line.contains("AbC123secret"))
    }

    /** The speed marks the test lanes read stay as they are. */
    @Test
    fun marksStayWhole() {
        assertEquals(
            "mark hearth-office-loaded 1840 (inApp-91c.js:7)",
            WebConsole.line("mark hearth-office-loaded 1840", "https://hearth.example/assets/inApp-91c.js", 7),
        )
        assertEquals("mark hearth-office-loaded 1840", WebConsole.line("mark hearth-office-loaded 1840", "", 0))
    }
}
