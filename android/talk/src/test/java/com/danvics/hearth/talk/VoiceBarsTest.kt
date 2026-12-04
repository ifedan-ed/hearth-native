package com.danvics.hearth.talk

import com.danvics.hearth.talk.platform.VoiceRecorder
import org.junit.Assert.assertEquals
import org.junit.Test

/** A voice note's bars. */
class VoiceBarsTest {
    @Test fun bars_resample_the_levels() {
        assertEquals(List(48) { 0 }, VoiceRecorder.bars(emptyList(), 48))
        val bars = VoiceRecorder.bars(List(96) { it }, 48)
        assertEquals(48, bars.size)
        assertEquals(1, bars[0])
        assertEquals(95, bars[47])
        assertEquals(List(48) { 7 }, VoiceRecorder.bars(listOf(7), 48))
    }
}
