package com.danvics.hearth.copilot

import com.danvics.hearth.copilot.ChatFollow.Place
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The web's following rule as the Android chat applies it. */
class ChatFollowTest {
    private val near = 100f
    private val tall = 900

    /** Following at the end, the list's first item shown being item 3. */
    private fun atEnd() = ChatFollow().also { it.follows(true, Place(3, 500), 0f, near, tall) }

    @Test
    fun aMoveUpStopsFollowingEvenWithinTheThreshold() {
        assertFalse(atEnd().follows(true, Place(3, 488), 12f, near, tall))
    }

    @Test
    fun aOnePixelMoveUpCounts() {
        assertFalse(atEnd().follows(true, Place(3, 499), 1.5f, near, tall))
    }

    @Test
    fun aListGettingShorterAtItsEndKeepsFollowing() {
        assertTrue(atEnd().follows(true, Place(3, 200), 0f, near, tall))
    }

    @Test
    fun wordsBelowLeaveItAsItWas() {
        assertTrue(atEnd().follows(true, Place(3, 500), 300f, near, tall))
        assertFalse(atEnd().follows(false, Place(3, 500), 300f, near, tall))
    }

    @Test
    fun comingBackNearTheEndFollowsAgainButNotFarFromIt() {
        val f = atEnd()
        assertFalse(f.follows(true, Place(2, 100), 900f, near, tall))
        assertFalse(f.follows(false, Place(2, 600), 400f, near, tall))
        assertTrue(f.follows(false, Place(3, 420), 60f, near, tall))
    }

    /** A question sent: the keyboard goes, the list at its end moves up
     *  with it and the new turn is below, all seen at once. */
    @Test
    fun theKeyboardGoingAsATurnIsAddedKeepsFollowing() {
        val f = atEnd()
        assertTrue(f.follows(true, Place(3, 100), Float.MAX_VALUE, near, tall + 600))
        // The person's move up from there still stops it.
        assertFalse(f.follows(true, Place(3, 90), Float.MAX_VALUE, near, tall + 600))
    }
}
