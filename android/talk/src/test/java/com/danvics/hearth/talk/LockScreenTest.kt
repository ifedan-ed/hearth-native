package com.danvics.hearth.talk

import com.danvics.hearth.talk.platform.LockScreen
import com.danvics.hearth.talk.platform.LockScreen.View
import org.junit.Assert.assertEquals
import org.junit.Test

/** While the lock screen is up, Talk draws a call and nothing else. */
class LockScreenTest {
    @Test fun unlocked_is_the_app() {
        assertEquals(View.App, LockScreen.view(locked = false, onCall = false, ringing = false))
        assertEquals(View.App, LockScreen.view(locked = false, onCall = true, ringing = true))
    }

    @Test fun locked_with_no_call_shows_nothing_of_the_account() =
        assertEquals(View.Nothing, LockScreen.view(locked = true, onCall = false, ringing = false))

    @Test fun locked_and_ringing_shows_the_ringing_call() =
        assertEquals(View.Ringing, LockScreen.view(locked = true, onCall = false, ringing = true))

    @Test fun locked_on_a_call_shows_the_call() {
        assertEquals(View.Call, LockScreen.view(locked = true, onCall = true, ringing = false))
        assertEquals(View.Call, LockScreen.view(locked = true, onCall = true, ringing = true))
    }

    /** In front and not locked, the ring shows in the app itself. */
    @Test fun a_ring_shows_over_the_app() =
        assertEquals(View.Ringing, LockScreen.view(locked = false, onCall = false, ringing = true))
}
