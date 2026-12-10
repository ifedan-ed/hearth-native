package com.danvics.hearth.talk

import com.danvics.hearth.talk.call.CallEngine
import com.danvics.hearth.talk.call.CallModel
import com.danvics.hearth.talk.call.CallPhase
import com.danvics.hearth.talk.model.CallJoin
import com.danvics.hearth.talk.model.TalkService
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
        override var onLost: () -> Unit = {}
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

    /** What the model tells Hearth as a call ends, over the samples. */
    private class Told(private val talk: TalkService) : TalkService by talk {
        val said = ArrayList<String>()
        override fun leftCall(callId: Long) { said += "left"; talk.leftCall(callId) }
        override fun hangUpCall(callId: Long) { said += "hung up"; talk.hangUpCall(callId) }
    }

    @Test fun hanging_up_tells_hearth_and_a_lost_call_only_ends_here() {
        // The person's own press is a hang-up Hearth hears of (a direct
        // chat's call is then over for both at once).
        val told = Told(Samples.talk())
        val m = CallModel(told, Recorder(), 2, "Ada Okafor", video = false, callId = null)
        m.hangUp()
        assertEquals(listOf("hung up"), told.said)

        // LiveKit giving the call up ends it on the screen (it once stayed
        // live, counting, without sound) and is no hang-up: the call may
        // go on for the others or on the person's other device.
        val lostTold = Told(Samples.talk())
        val engine = Recorder()
        val lost = CallModel(lostTold, engine, 2, "Ada Okafor", video = false, callId = null)
        assertTrue(lost.ui.value.phase is CallPhase.Live)
        engine.onLost()
        assertEquals(CallPhase.Ended(null), lost.ui.value.phase)
        assertEquals(listOf("left"), lostTold.said)
        assertEquals("leave", engine.asked.last())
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
