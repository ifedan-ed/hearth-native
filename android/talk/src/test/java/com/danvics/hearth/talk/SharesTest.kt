package com.danvics.hearth.talk

import com.danvics.hearth.talk.platform.Shared
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** What is taken of a share from another app (the intent itself is read
 *  in ShareFlowTest, on the device). */
class SharesTest {
    private val own = { authority: String -> authority == "com.danvics.hearth.talk.camera" }

    @Test fun the_text_or_else_the_subject() {
        assertEquals("https://example.com/bread", Shared.words(" https://example.com/bread\n", "Bread recipe"))
        assertEquals("Bread recipe", Shared.words(null, "Bread recipe"))
        assertEquals("Bread recipe", Shared.words("  ", " Bread recipe "))
        assertEquals("", Shared.words(null, null))
    }

    @Test fun another_apps_content_is_taken() {
        assertTrue(Shared.takes("content", "media", own))
        assertTrue(Shared.takes("content", "10@media", own))
        assertTrue(Shared.takes("content", "com.danvics.hearth.documents", own))
    }

    @Test fun paths_and_talks_own_providers_are_not() {
        assertFalse(Shared.takes("file", "", own))
        assertFalse(Shared.takes("file", null, own))
        assertFalse(Shared.takes("android.resource", "com.danvics.hearth.talk", own))
        assertFalse(Shared.takes(null, null, own))
        assertFalse(Shared.takes("content", null, own))
        assertFalse(Shared.takes("content", "com.danvics.hearth.talk.camera", own))
        assertFalse(Shared.takes("content", "0@com.danvics.hearth.talk.camera", own))
        assertFalse(Shared.takes("content", "x@0@com.danvics.hearth.talk.camera", own))
    }

    /** One activity takes shares: one Hearth Talk in the share sheet. */
    @Test fun one_place_takes_shares() {
        val activities = File("src/main/AndroidManifest.xml").readText().split("<activity").drop(1)
        val taking = activities.filter { it.contains("android.intent.action.SEND\"") }
        assertEquals(1, taking.size)
        assertTrue(taking[0].contains("android:name=\".app.TalkActivity\""))
        assertTrue(taking[0].contains("android.intent.action.SEND_MULTIPLE\""))
    }
}
