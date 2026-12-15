package com.danvics.hearth.push

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** Hearth's unread-count push read from its data as Hearth sends it ({kind: "badge", badge: N}), every other push left alone, and the tag Hearth's notifications are shown under. */
class BadgeCountTest {
    @Test
    fun theCountOfABadgePush() {
        assertEquals(3, Notifications.badgeCount(mapOf("kind" to "badge", "badge" to "3")))
        assertEquals(0, Notifications.badgeCount(mapOf("kind" to "badge", "badge" to "0")))
        assertEquals(0, Notifications.badgeCount(mapOf("kind" to "badge", "badge" to "-2")))
    }

    @Test
    fun otherPushesAreNotCounts() {
        assertNull(Notifications.badgeCount(mapOf("kind" to "share", "id" to "7", "link" to "/files")))
        assertNull(Notifications.badgeCount(mapOf("kind" to "badge")))
        assertNull(Notifications.badgeCount(emptyMap()))
        // The name the app read before, which Hearth never sent.
        assertNull(Notifications.badgeCount(mapOf("kind" to "badge", "count" to "3")))
    }

    @Test
    fun aShownNotificationIsFoundByItsTag() {
        assertEquals("n7", Notifications.tag(7))
        assertEquals(7L, Notifications.idOf(Notifications.tag(7)))
        // Shown without Hearth's id (Firebase's own tag, none at all).
        assertNull(Notifications.idOf("FCM-Notification:12345"))
        assertNull(Notifications.idOf(null))
        assertNull(Notifications.idOf("n"))
    }
}
