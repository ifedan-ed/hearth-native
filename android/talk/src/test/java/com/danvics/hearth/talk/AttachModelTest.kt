package com.danvics.hearth.talk

import com.danvics.hearth.talk.attach.AttachModel
import com.danvics.hearth.talk.platform.VoiceRecorder
import org.junit.Assert.assertEquals
import org.junit.Test

/** The attach strip's choices, and a voice note's bars. */
class AttachModelTest {
    @Test fun chosen_in_tap_order() {
        val m = AttachModel(listOf("a", "b", "c"))
        m.toggle("c"); m.toggle("a")
        assertEquals(1, m.ui.value.number("c"))
        assertEquals(2, m.ui.value.number("a"))
        assertEquals(0, m.ui.value.number("b"))
        m.toggle("c")
        assertEquals(1, m.ui.value.number("a"))
        assertEquals(listOf("a"), m.take())
        assertEquals(emptyList<String>(), m.ui.value.chosen)
    }

    @Test fun bars_resample_the_levels() {
        assertEquals(List(48) { 0 }, VoiceRecorder.bars(emptyList(), 48))
        val bars = VoiceRecorder.bars(List(96) { it }, 48)
        assertEquals(48, bars.size)
        assertEquals(1, bars[0])
        assertEquals(95, bars[47])
        assertEquals(List(48) { 7 }, VoiceRecorder.bars(listOf(7), 48))
    }
}
