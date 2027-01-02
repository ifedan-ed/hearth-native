package com.danvics.hearth.talk.meet

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.MeetingCallState
import com.danvics.hearth.core.MeetingInfo
import com.danvics.hearth.core.TalkMeetingInterface
import com.danvics.hearth.talk.call.CallModel.Companion.CAMERA_STILL_ON
import com.danvics.hearth.talk.call.CallModel.Companion.NOT_MUTED
import com.danvics.hearth.talk.model.said
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

/** Where the visitor is in a meeting (the web's meeting page, step by step). */
sealed interface MeetingStage {
    data object Loading : MeetingStage
    /** Ended, or no such meeting. */
    data class Gone(val ended: Boolean) : MeetingStage
    /** A visitor not signed in types a name first. */
    data object Name : MeetingStage
    /** Ready to join: with video or audio only. */
    data object Ready : MeetingStage
    /** Knocked: waiting in the lobby to be let in. */
    data object Waiting : MeetingStage
    data object TurnedAway : MeetingStage
    /** Held on another service: its [page] on the web is opened instead. */
    data class Elsewhere(val page: String) : MeetingStage
    data class InCall(val callId: Long) : MeetingStage
    /** Hung up (the screen closes). */
    data object Left : MeetingStage
}

/** The meeting screen's state. */
data class MeetingUi(
    val stage: MeetingStage = MeetingStage.Loading,
    val info: MeetingInfo? = null,
    val name: String = "",
    val video: Boolean = true,
    val mic: Boolean = true,
    val camera: Boolean = true,
    val chatOpen: Boolean = false,
    val error: String? = null,
    /** Hearth refused this person's End for everyone (403): not offered again. */
    val endRefused: Boolean = false,
    /** The call closed without a hang-up here; the meeting may be joined again. */
    val callOver: Boolean = false,
)

/**
 * A meeting by its link (Hearth's talk-meeting-*; docs/manual/user/talk.md,
 * "Joining a meeting"), as the web's page does it: the meeting read, a
 * name typed when the visitor is not signed in, Join with video or audio
 * only, and the lobby: asking for the call is the knock, asked again every
 * few seconds until someone lets the visitor in (or turns them away). In
 * the call, those who may let others in see who waits; the chat goes over
 * the call's data channel ([MeetingMedia]).
 */
class MeetingModel(
    private val meeting: TalkMeetingInterface,
    val media: MeetingMedia,
    /** How often the lobby knocks and the waiting list is read again. */
    private val everyMs: Long = 3000,
    /** Keeps the meeting going while Talk is behind other apps. */
    private val hold: MeetingHold = MeetingHold {},
) : ViewModel() {
    private val state = MutableStateFlow(MeetingUi())
    val ui: StateFlow<MeetingUi> = state.asStateFlow()
    private var polling: Job? = null
    /** The call was entered, so its room must be let go of at the end. */
    private var entered = false

    init {
        viewModelScope.launch { load() }
        viewModelScope.launch { state.map(::use).distinctUntilChanged().drop(1).collect(hold::uses) }
        viewModelScope.launch { media.lost.collect { lost() } }
    }

    /** What the meeting uses while waiting to be let in and in the call. */
    private fun use(ui: MeetingUi): MeetingUse? = when (ui.stage) {
        MeetingStage.Waiting, is MeetingStage.InCall -> MeetingUse(ui.info?.title.orEmpty(), ui.mic, ui.camera)
        else -> null
    }

    /** The call closed from the other side: the meeting is over, or it is
     *  offered again as before joining. */
    private suspend fun lost() {
        if (state.value.stage !is MeetingStage.InCall) return
        polling?.cancel()
        val info = runCatching { meeting.info() }.getOrNull()
        if (state.value.stage !is MeetingStage.InCall) return
        state.update {
            it.copy(info = info ?: it.info, stage = info?.let(::stageOf) ?: MeetingStage.Ready, chatOpen = false, callOver = true)
        }
    }

    private suspend fun load() {
        val info = try {
            meeting.info()
        } catch (e: CoreException) {
            state.update { it.copy(stage = MeetingStage.Gone(ended = false), error = e.said()) }
            return
        }
        state.update { it.copy(info = info, stage = stageOf(info)) }
    }

    private fun stageOf(info: MeetingInfo): MeetingStage = info.webPage?.let { MeetingStage.Elsewhere(it) } ?: when {
        info.ended -> MeetingStage.Gone(ended = true)
        info.lobby == "refused" -> MeetingStage.TurnedAway
        info.me.isEmpty() -> MeetingStage.Name
        else -> MeetingStage.Ready
    }

    fun setName(name: String) = state.update { it.copy(name = name) }

    /** A guest's name typed: comes in under it. */
    fun continueAsGuest() {
        val name = state.value.name.trim()
        if (name.isEmpty()) return
        viewModelScope.launch {
            runCatching { meeting.joinAsGuest(name) }
                .onSuccess { info -> state.update { it.copy(info = info, stage = stageOf(info), error = null) } }
                .onFailure { e -> state.update { it.copy(error = e.said()) } }
        }
    }

    /** Join with video or audio only: the call, or the lobby. */
    fun join(video: Boolean) {
        state.update { it.copy(video = video, camera = video, mic = true, error = null, callOver = false) }
        viewModelScope.launch { knock() }
    }

    private suspend fun knock() {
        val answer = try {
            meeting.call(state.value.video)
        } catch (e: CoreException) {
            state.update { it.copy(error = e.said(), stage = MeetingStage.Ready) }
            return
        }
        when (answer) {
            is MeetingCallState.Joined -> enter(answer)
            MeetingCallState.Waiting -> {
                state.update { it.copy(stage = MeetingStage.Waiting) }
                poll { knock() }
            }
            MeetingCallState.TurnedAway -> state.update { it.copy(stage = MeetingStage.TurnedAway) }
        }
    }

    private suspend fun enter(j: MeetingCallState.Joined) {
        polling?.cancel()
        entered = true
        state.update { it.copy(stage = MeetingStage.InCall(j.callId)) }
        runCatching { media.connect(j.url, j.token, state.value.video) }
            .onSuccess { on ->
                // Coming in turns both on: what was turned off meanwhile goes
                // off again. Joined with audio only it leaves the camera
                // alone, so a choice made meanwhile stands.
                val mic = if (on.microphone && !state.value.mic) media.setMicrophone(false) else on.microphone
                state.update { it.copy(mic = mic) }
                if (state.value.video) {
                    val camera = if (on.camera && !state.value.camera) media.setCamera(false) else on.camera
                    state.update { it.copy(camera = camera) }
                }
            }
            .onFailure { e -> state.update { it.copy(error = e.said()) } }
        // Those who let others in see who waits, read again every few seconds.
        if (state.value.info?.admits == true) poll { refresh() }
    }

    /** Asks again after a few seconds, once (each answer decides the next). */
    private fun poll(again: suspend () -> Unit) {
        polling?.cancel()
        polling = viewModelScope.launch {
            delay(everyMs)
            if (isActive) again()
        }
    }

    private suspend fun refresh() {
        runCatching { meeting.info() }.onSuccess { info -> state.update { it.copy(info = info) } }
        if (state.value.stage is MeetingStage.InCall) poll { refresh() }
    }

    /** Stops waiting in the lobby. */
    fun cancelWaiting() {
        polling?.cancel()
        state.update { it.copy(stage = MeetingStage.Ready) }
    }

    fun admit(who: List<Long>, admit: Boolean) {
        viewModelScope.launch { decided { meeting.decide(who, admit) } }
    }

    fun setDoor(open: Boolean) {
        viewModelScope.launch { decided { meeting.setDoor(open) } }
    }

    /** The meeting as Hearth gives it back; what it did not do is said, and
     *  the screen stays as it was. */
    private suspend fun decided(ask: suspend () -> MeetingInfo) {
        runCatching { ask() }
            .onSuccess { info -> state.update { it.copy(info = info, error = null) } }
            .onFailure { e -> state.update { it.copy(error = e.said()) } }
    }

    /** Shown as the microphone then is: one that could not be turned off is
     *  still heard, and said to be. */
    fun toggleMic() {
        viewModelScope.launch {
            val on = !state.value.mic
            val now = media.setMicrophone(on)
            state.update { it.copy(mic = now, error = if (now && !on) NOT_MUTED else it.error?.takeIf { e -> e != NOT_MUTED }) }
        }
    }

    /** As the microphone: one that could not be turned off is still seen. */
    fun toggleCamera() {
        viewModelScope.launch {
            val on = !state.value.camera
            val now = media.setCamera(on)
            state.update { it.copy(camera = now, error = if (now && !on) CAMERA_STILL_ON else it.error?.takeIf { e -> e != CAMERA_STILL_ON }) }
        }
    }

    fun setChatOpen(open: Boolean) {
        media.chatSeen(open)
        state.update { it.copy(chatOpen = open) }
    }

    /**
     * Hangs up. End for everyone: the organiser ends the meeting itself; the
     * event's other Hearth people end its call (Hearth's
     * talk-meeting-call-end). Hearth refusing that (403) leaves this person
     * in the call and takes the choice away.
     */
    fun leave(endForEveryone: Boolean = false) {
        val stage = state.value.stage
        val organising = state.value.info?.organising == true
        viewModelScope.launch {
            if (endForEveryone && stage is MeetingStage.InCall) {
                val ended = try {
                    if (organising) meeting.end().let { true } else meeting.endCall(stage.callId)
                } catch (e: CoreException) {
                    // Not ended: still in the call, to try again or leave.
                    state.update { it.copy(error = e.said()) }
                    return@launch
                }
                if (!ended) {
                    state.update { it.copy(endRefused = true) }
                    return@launch
                }
            }
            polling?.cancel()
            media.leave()
            if (stage is MeetingStage.InCall) runCatching { meeting.leave(stage.callId) }
            state.update { it.copy(stage = MeetingStage.Left) }
        }
    }

    override fun onCleared() {
        polling?.cancel()
        hold.uses(null)
        // The screen went without Leave (swiped away, Back): out of the
        // call, which must not keep the microphone. The model's own scope
        // is over here.
        if (!entered || state.value.stage == MeetingStage.Left) return
        val call = (state.value.stage as? MeetingStage.InCall)?.callId
        MainScope().launch {
            media.leave()
            if (call != null) runCatching { meeting.leave(call) }
        }
    }
}
