package com.danvics.hearth.talk.call

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.danvics.hearth.talk.model.CallJoin
import com.danvics.hearth.talk.model.TalkEvent
import com.danvics.hearth.talk.model.TalkService
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/**
 * The media side of a call, behind the screen's model: LiveKit in the app
 * (LiveKitEngine), stills in the test builds (the sample calls). The
 * engine connects with what Hearth gave ([CallJoin]: the address, the
 * token, the call's key) and switches the person's microphone, camera and
 * speaker.
 */
interface CallEngine {
    /** Connects and publishes the microphone (and the camera when [video]). */
    suspend fun connect(join: CallJoin, video: Boolean)
    fun setMicrophone(on: Boolean)
    fun setCamera(on: Boolean)
    fun flipCamera()
    fun setSpeaker(on: Boolean)
    /** The call's key changed (someone joined or left): the frames' new key. */
    fun rekey(key: ByteArray, index: Int)
    /** Whether the other side's video is coming. */
    val remoteVideo: StateFlow<Boolean>
    /** Called when the connection is gone for good and not by [leave]:
     *  LiveKit gave up mending it, the room closed, or the person joined
     *  from another device. Set by the call's model. */
    var onLost: () -> Unit
    suspend fun leave()
}

/** Where the call stands. */
sealed interface CallPhase {
    /** Asking Hearth and connecting. */
    data object Connecting : CallPhase
    /** Connected since [sinceMs] (the clock's value then). */
    data class Live(val sinceMs: Long) : CallPhase
    /** Over; [problem] when it failed. */
    data class Ended(val problem: String?) : CallPhase
}

/** The call screen's state. [elapsedS] counts while live. */
data class CallUi(
    val roomId: Long,
    val name: String,
    val video: Boolean,
    val phase: CallPhase = CallPhase.Connecting,
    val microphone: Boolean = true,
    val camera: Boolean = video,
    val speaker: Boolean = video,
    val frontCamera: Boolean = true,
    val elapsedS: Long = 0,
)

/**
 * One call, started here or answered ([callId] given). The system knows of
 * it through the platform's call service (ConnectionService), which the
 * screen tells; this model talks to Hearth and the engine only.
 */
class CallModel(
    private val talk: TalkService,
    private val engine: CallEngine,
    roomId: Long,
    name: String,
    video: Boolean,
    private val callId: Long?,
    private val clock: () -> Long = System::currentTimeMillis,
) : ViewModel() {
    private val state = MutableStateFlow(CallUi(roomId, name, video))
    val ui: StateFlow<CallUi> = state.asStateFlow()
    /** Whether the other side's video is coming (else their photo shows). */
    val remoteVideo: StateFlow<Boolean> get() = engine.remoteVideo
    private var ticking: Job? = null
    private var join: CallJoin? = null

    init {
        // A call LiveKit lost is over on this screen too; it once stayed
        // "live", its clock counting, with no sound. Not a hang-up: the
        // call may go on for the others, or on the person's other device.
        engine.onLost = { viewModelScope.launch { end(null) } }
        viewModelScope.launch { connect() }
        viewModelScope.launch {
            talk.events.collect { e ->
                when (e) {
                    is TalkEvent.CallKey -> if (e.callId == join?.callId) engine.rekey(e.key, e.keyIndex)
                    is TalkEvent.CallChanged -> if (e.callId == join?.callId && !e.active) end(null)
                    else -> Unit
                }
            }
        }
    }

    private suspend fun connect() {
        val s = state.value
        try {
            val j = if (callId != null) talk.joinCall(s.roomId, callId) else talk.startCall(s.roomId, s.video)
            join = j
            engine.connect(j, s.video)
            engine.setSpeaker(s.speaker)
            state.update { it.copy(phase = CallPhase.Live(clock())) }
            ticking = viewModelScope.launch {
                while (true) {
                    val live = state.value.phase as? CallPhase.Live ?: break
                    state.update { it.copy(elapsedS = (clock() - live.sinceMs) / 1000) }
                    delay(1000)
                }
            }
        } catch (e: Exception) {
            if (e is kotlinx.coroutines.CancellationException) throw e
            end(e.message ?: "")
        }
    }

    fun toggleMicrophone() {
        val on = !state.value.microphone
        engine.setMicrophone(on)
        state.update { it.copy(microphone = on) }
    }

    fun toggleCamera() {
        val on = !state.value.camera
        engine.setCamera(on)
        state.update { it.copy(camera = on) }
    }

    fun toggleSpeaker() {
        val on = !state.value.speaker
        engine.setSpeaker(on)
        state.update { it.copy(speaker = on) }
    }

    fun flipCamera() {
        engine.flipCamera()
        state.update { it.copy(frontCamera = !it.frontCamera) }
    }

    /** The person hangs up: Hearth is told, so the call is over for the
     *  other side of a direct chat at once. */
    fun hangUp() {
        viewModelScope.launch { end(null, hungUp = true) }
    }

    /** Ends the call on this screen. [hungUp]: by the person's own press,
     *  which Hearth is told; otherwise the call ended, failed or was lost,
     *  and only this device is out of it. */
    private suspend fun end(problem: String?, hungUp: Boolean = false) {
        if (state.value.phase is CallPhase.Ended) return
        ticking?.cancel()
        state.update { it.copy(phase = CallPhase.Ended(problem)) }
        runCatching { engine.leave() }
        join?.let { if (hungUp) talk.hangUpCall(it.callId) else talk.leftCall(it.callId) }
    }

    override fun onCleared() {
        // The screen went without hanging up (the activity finished): the
        // engine must not keep the microphone.
        // viewModelScope is already cancelled here: a scope of its own.
        if (state.value.phase !is CallPhase.Ended) kotlinx.coroutines.MainScope().launch { runCatching { engine.leave() } }
    }

    companion object {
        /** "12:48", "1:02:05": a call's length as the screen shows it. */
        fun duration(s: Long): String =
            if (s >= 3600) "%d:%02d:%02d".format(s / 3600, s / 60 % 60, s % 60) else "%d:%02d".format(s / 60, s % 60)
    }
}
