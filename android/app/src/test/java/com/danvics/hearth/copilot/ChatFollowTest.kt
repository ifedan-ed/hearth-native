package com.danvics.hearth.copilot

import com.danvics.hearth.copilot.ChatFollow.Place
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The web's following rule as the Android chat applies it. */
class ChatFollowTest {
    private val near = 100f

    /** Following at the end, the list's first item shown being item 3. */
    private fun atEnd() = ChatFollow().also { it.follows(true, Place(3, 500), 0f, near) }

    @Test
    fun aMoveUpStopsFollowingEvenWithinTheThreshold() {
        assertFalse(atEnd().follows(true, Place(3, 488), 12f, near))
    }

    @Test
    fun aOnePixelMoveUpCounts() {
        assertFalse(atEnd().follows(true, Place(3, 499), 1.5f, near))
    }

    @Test
    fun aListGettingShorterAtItsEndKeepsFollowing() {
        assertTrue(atEnd().follows(true, Place(3, 200), 0f, near))
    }

    @Test
    fun wordsBelowLeaveItAsItWas() {
        assertTrue(atEnd().follows(true, Place(3, 500), 300f, near))
        assertFalse(atEnd().follows(false, Place(3, 500), 300f, near))
    }

    @Test
    fun comingBackNearTheEndFollowsAgainButNotFarFromIt() {
        val f = atEnd()
        assertFalse(f.follows(true, Place(2, 100), 900f, near))
        assertFalse(f.follows(false, Place(2, 600), 400f, near))
        assertTrue(f.follows(false, Place(3, 420), 60f, near))
    }
}
