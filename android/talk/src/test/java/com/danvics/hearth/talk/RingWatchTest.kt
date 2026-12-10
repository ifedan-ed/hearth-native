package com.danvics.hearth.talk

import com.danvics.hearth.talk.call.RingWatch
import com.danvics.hearth.talk.call.StallWatch
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** A phone's ring ends by itself and on word from elsewhere; a call's media standing still. */
class RingWatchTest {
    /** The scheduler as a list: what is due, run by hand. */
    private class Timers {
        val due = ArrayList<Pair<Long, () -> Unit>>()
        val schedule = { ms: Long, block: () -> Unit ->
            val t = ms to block
            due += t
            val cancel: () -> Unit = { due.remove(t) }
            cancel
        }
        fun fire() = due.toList().forEach { (_, b) -> due.removeAll { it.second === b }; b() }
    }

    @Test fun a_ring_stops_by_itself_after_45_seconds() {
        val timers = Timers()
        val stopped = ArrayList<Long>()
        val w = RingWatch(timers.schedule) { stopped += it }
        w.started(7)
        assertEquals(listOf(45_000L), timers.due.map { it.first })
        timers.fire()
        assertEquals(listOf(7L), stopped)
        // A later stop for it does nothing more.
        w.stopped(7)
        assertEquals(listOf(7L), stopped)
    }

    @Test fun word_from_elsewhere_stops_it_at_once_and_its_timer_goes() {
        val timers = Timers()
        val stopped = ArrayList<Long>()
        val w = RingWatch(timers.schedule) { stopped += it }
        w.started(7)
        w.stopped(8)
        assertTrue("another call's word stops nothing", stopped.isEmpty())
        w.stopped(7)
        assertEquals(listOf(7L), stopped)
        assertTrue(timers.due.isEmpty())
    }

    @Test fun answered_here_the_timer_goes_and_a_new_ring_starts_afresh() {
        val timers = Timers()
        val stopped = ArrayList<Long>()
        val w = RingWatch(timers.schedule) { stopped += it }
        w.started(7)
        w.done()
        assertTrue(timers.due.isEmpty())
        w.started(9)
        w.started(10)
        assertEquals("one ring at a time: the older timer went", 1, timers.due.size)
        timers.fire()
        assertEquals(listOf(10L), stopped)
    }

    @Test fun media_standing_still_for_two_and_a_half_seconds() {
        val s = StallWatch()
        assertFalse(s.sample(100, 0))
        assertFalse(s.sample(100, 2_400))
        assertTrue(s.sample(100, 2_500))
        assertFalse(s.sample(101, 2_600))
        assertFalse(s.sample(null, 9_000))
        assertFalse(s.sample(101, 9_500))
        assertFalse(s.sample(101, 11_999))
        assertTrue(s.sample(101, 12_000))
    }
}
