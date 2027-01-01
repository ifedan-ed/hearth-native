package com.danvics.hearth.share

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.Instant
import java.time.ZoneOffset

/** The share sheet's routing and the names shared files keep. */
class ShareTargetTest {
    @Test
    fun filesForStreamsNoteForWordsAndLinks() {
        assertEquals(ShareDestination.FILES, ShareTarget.destination(1))
        assertEquals(ShareDestination.FILES, ShareTarget.destination(5))
        assertEquals(ShareDestination.NOTE, ShareTarget.destination(0))
    }

    /** Another app's provider alone: never a file's path, nor a provider
     *  of Hearth's, which Hearth would read with its own rights. */
    @Test
    fun onlyAnotherAppsFilesAreTaken() {
        val own = "com.danvics.hearth"
        assertTrue(ShareTarget.takes("content", "com.google.android.apps.photos", own))
        assertTrue("Hearth Talk is another app", ShareTarget.takes("content", "com.danvics.hearth.talk", own))
        assertTrue("one Android does not name", ShareTarget.takes("content", null, own))
        assertFalse(ShareTarget.takes("content", own, own))
        assertFalse(ShareTarget.takes("file", null, own))
        assertFalse(ShareTarget.takes(null, null, own))
    }

    @Test
    fun kindsByType() {
        assertEquals(SharedKind.PICTURE, ShareTarget.kind("image/heic"))
        assertEquals(SharedKind.PICTURE, ShareTarget.kind("image/jpeg"))
        assertEquals(SharedKind.MOVIE, ShareTarget.kind("video/mp4"))
        assertEquals(SharedKind.FILE, ShareTarget.kind("application/pdf"))
        assertEquals(SharedKind.FILE, ShareTarget.kind(null))
    }

    @Test
    fun datedNamesForStreamsWithoutOne() {
        val at = Instant.parse("2025-12-10T14:03:22Z")
        assertEquals("Photo 2025-12-10 14.03.22.jpg", ShareTarget.dated(SharedKind.PICTURE, "jpg", at, ZoneOffset.UTC))
        assertEquals("Video 2025-12-10 14.03.22.mp4", ShareTarget.dated(SharedKind.MOVIE, "mp4", at, ZoneOffset.UTC))
        assertEquals("File 2025-12-10 14.03.22", ShareTarget.dated(SharedKind.FILE, null, at, ZoneOffset.UTC))
    }

    @Test
    fun namesOfOneShareAreMadeDistinct() {
        assertEquals(
            listOf("PXL_1.jpg", "PXL_1 (2).jpg", "Scan.pdf", "pxl_1 (3).jpg", "Notes", "Notes (2)"),
            ShareTarget.distinct(listOf("PXL_1.jpg", "PXL_1.jpg", "Scan.pdf", "pxl_1.jpg", "Notes", "Notes")),
        )
    }
}
