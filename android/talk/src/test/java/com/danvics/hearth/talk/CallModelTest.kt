package com.danvics.hearth.talk

import com.danvics.hearth.talk.call.CallEngine
import com.danvics.hearth.talk.call.CallModel
import com.danvics.hearth.talk.call.CallPhase
import com.danvics.hearth.talk.model.CallJoin
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** A call's model over an engine that records what it is asked. */
class CallModelTest {
    @get:Rule val main = MainRule()

    private class Recorder(private val fail: Boolean = false) : CallEngine {
        val asked = ArrayList<String>()
        var joined: CallJoin? = null
        override val remoteVideo: StateFlow<Boolean> = MutableStateFlow(false)
        override suspend fun connect(join: CallJoin, video: Boolean) {
            if (fail) error("no route")
            joined = join
            asked += "connect video=$video"
        }
        override fun setMicrophone(on: Boolean) { asked += "mic $on" }
        override fun setCamera(on: Boolean) { asked += "camera $on" }
        override fun flipCamera() { asked += "flip" }
        override fun setSpeaker(on: Boolean) { asked += "speaker $on" }
        override fun rekey(key: ByteArray, index: Int) { asked += "rekey $index" }
        override suspend fun leave() { asked += "leave" }
    }

    @Test fun a_call_connects_switches_and_hangs_up() {
        val engine = Recorder()
        var clock = 1_000L
        val m = CallModel(Samples.talk(), engine, 2, "Ada Okafor", video = true, callId = null) { clock }
        assertTrue(m.ui.value.phase is CallPhase.Live)
        assertEquals(32, engine.joined?.key?.size)
        m.toggleMicrophone()
        assertFalse(m.ui.value.microphone)
        m.toggleSpeaker()
        m.flipCamera()
        m.hangUp()
        assertEquals(CallPhase.Ended(null), m.ui.value.phase)
        assertEquals(listOf("connect video=true", "speaker true", "mic false", "speaker false", "flip", "leave"), engine.asked)
    }

    @Test fun a_failed_connect_ends_with_its_reason() {
        val m = CallModel(Samples.talk(), Recorder(fail = true), 2, "Ada Okafor", video = false, callId = null)
        assertEquals(CallPhase.Ended("no route"), m.ui.value.phase)
    }

    @Test fun durations() {
        assertEquals("0:42", CallModel.duration(42))
        assertEquals("12:48", CallModel.duration(768))
        assertEquals("1:02:05", CallModel.duration(3725))
    }
}
