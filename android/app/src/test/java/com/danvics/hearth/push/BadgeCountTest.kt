package com.danvics.hearth.push

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** Hearth's unread-count push read from its data, and every other push left alone. */
class BadgeCountTest {
    @Test
    fun theCountOfABadgePush() {
        assertEquals(3, Notifications.badgeCount(mapOf("kind" to "badge", "count" to "3")))
        assertEquals(0, Notifications.badgeCount(mapOf("kind" to "badge", "count" to "0")))
        assertEquals(0, Notifications.badgeCount(mapOf("kind" to "badge", "count" to "-2")))
    }

    @Test
    fun otherPushesAreNotCounts() {
        assertNull(Notifications.badgeCount(mapOf("kind" to "share", "id" to "7", "link" to "/files")))
        assertNull(Notifications.badgeCount(mapOf("kind" to "badge")))
        assertNull(Notifications.badgeCount(emptyMap()))
    }
}
