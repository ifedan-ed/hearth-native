package com.danvics.hearth.copilot

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The web's following rule as the Android chat applies it. */
class ChatFollowTest {
    private val near = 100f

    @Test
    fun aMoveUpStopsFollowingEvenWithinTheThreshold() {
        val f = ChatFollow()
        assertFalse(f.follows(true, dy = 12f, below = 12f, near = near))
    }

    @Test
    fun aSlowDragAddsUpToAMoveUp() {
        val f = ChatFollow()
        var on = true
        repeat(4) { i -> on = f.follows(on, dy = 0.4f, below = 0.4f * (i + 1), near = near) }
        assertFalse(on)
    }

    @Test
    fun aMoveUpThatKeepsTheEndInViewKeepsFollowing() {
        val f = ChatFollow()
        assertTrue(f.follows(true, dy = 5f, below = 0f, near = near))
    }

    @Test
    fun comingBackNearTheEndFollowsAgainButNotFarFromIt() {
        val f = ChatFollow()
        assertFalse(f.follows(false, dy = -50f, below = 400f, near = near))
        assertTrue(f.follows(false, dy = -50f, below = 60f, near = near))
    }

    @Test
    fun aMoveDownCancelsTheDriftSoFar() {
        val f = ChatFollow()
        var on = f.follows(true, dy = 0.8f, below = 0.8f, near = near)
        on = f.follows(on, dy = -0.5f, below = 0.3f, near = near)
        on = f.follows(on, dy = 0.8f, below = 1.1f, near = near)
        assertTrue(on)
    }
}
