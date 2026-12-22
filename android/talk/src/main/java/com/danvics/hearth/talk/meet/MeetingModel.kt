package com.danvics.hearth.talk.meet

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.MeetingCallState
import com.danvics.hearth.core.MeetingInfo
import com.danvics.hearth.core.MeetingServiceJoin
import com.danvics.hearth.core.TalkMeetingInterface
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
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
    /** An outside service's address to open now (the screen opens it and
     *  says [MeetingModel.opened]): short-lived, never kept. */
    val open: String? = null,
    /** Hearth refused this person's End for everyone (403): not offered again. */
    val endRefused: Boolean = false,
)

/**
 * A meeting by its link (Hearth's talk-meeting-*; docs/manual/user/talk.md,
 * "Joining a meeting"), as the web's page does it: the meeting read, a
 * name typed when the visitor is not signed in, Join with video or audio
 * only, and the lobby: asking for the call is the knock, asked again every
 * few seconds until someone lets the visitor in (or turns them away). In
 * the call, those who may let others in see who waits; the chat goes over
 * the call's data channel ([MeetingMedia]).
 *
 * A meeting held on an outside service (plugNmeet, Zoom, ...) has no call
 * here: the same lobby gives the service's own address, which the screen
 * opens in a browser. This page stays behind it, with who waits.
 */
class MeetingModel(
    private val meeting: TalkMeetingInterface,
    val media: MeetingMedia,
    /** How often the lobby knocks and the waiting list is read again. */
    private val everyMs: Long = 3000,
) : ViewModel() {
    private val state = MutableStateFlow(MeetingUi())
    val ui: StateFlow<MeetingUi> = state.asStateFlow()
    private var polling: Job? = null
    /** An outside service is being asked: a second press asks nothing. */
    private var asking = false
    /** The meeting's screen is in front. An outside service's address is
     *  good for a short time and opens only from there: one that comes
     *  while it is not is let go, and asked for again. */
    var visible = true

    init {
        viewModelScope.launch { load() }
    }

    private suspend fun load() {
        val info = try {
            meeting.info()
        } catch (e: CoreException) {
            state.update { it.copy(stage = MeetingStage.Gone(ended = true), error = e.message) }
            return
        }
        state.update { it.copy(info = info, stage = stageOf(info)) }
    }

    private fun stageOf(info: MeetingInfo): MeetingStage = when {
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
                .onFailure { e -> state.update { it.copy(error = e.message) } }
        }
    }

    /** Join with video or audio only: the call, or the lobby. */
    fun join(video: Boolean) {
        if (state.value.info?.service != null && asking) return
        state.update { it.copy(video = video, camera = video, error = null) }
        viewModelScope.launch { knock() }
    }

    private suspend fun knock() {
        state.value.info?.service?.let { return knockAt(it.id) }
        val answer = try {
            meeting.call(state.value.video)
        } catch (e: CoreException) {
            state.update { it.copy(error = e.message, stage = MeetingStage.Ready) }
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

    /** The outside service [id] asked for: its address, or the lobby. */
    private suspend fun knockAt(id: String) {
        asking = true
        val answer = try {
            meeting.openService(id)
        } catch (e: CoreException) {
            state.update { it.copy(error = e.message, stage = MeetingStage.Ready) }
            return
        } finally {
            asking = false
        }
        when (answer) {
            is MeetingServiceJoin.Open ->
                if (visible) state.update { it.copy(stage = MeetingStage.Ready, open = answer.url) } else poll { knock() }
            MeetingServiceJoin.Waiting -> {
                state.update { it.copy(stage = MeetingStage.Waiting) }
                poll { knock() }
            }
            MeetingServiceJoin.TurnedAway -> state.update { it.copy(stage = MeetingStage.TurnedAway) }
        }
    }

    /** The screen opened the outside service's address. */
    fun opened() = state.update { it.copy(open = null) }

    /** The meeting's page on the web (a service this build does not know). */
    fun page(): String = meeting.page()

    /** Reads an outside service's meeting again every few seconds while its
     *  page is in front: who waits, whether it can be joined yet, its end. */
    suspend fun watch() {
        while (true) {
            delay(everyMs)
            val stage = state.value.stage
            if (state.value.info?.service == null || stage is MeetingStage.Gone || stage == MeetingStage.TurnedAway) continue
            val now = runCatching { meeting.info() }.getOrNull() ?: continue
            if (now.ended) polling?.cancel()
            state.update { it.copy(info = now, stage = if (now.ended) MeetingStage.Gone(ended = true) else it.stage) }
        }
    }

    private suspend fun enter(j: MeetingCallState.Joined) {
        polling?.cancel()
        state.update { it.copy(stage = MeetingStage.InCall(j.callId)) }
        runCatching { media.connect(j.url, j.token, state.value.video) }
            .onSuccess { on -> state.update { it.copy(mic = on.microphone, camera = on.camera) } }
            .onFailure { e -> state.update { it.copy(error = e.message) } }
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
        viewModelScope.launch { runCatching { meeting.decide(who, admit) }.onSuccess { info -> state.update { it.copy(info = info) } } }
    }

    fun setDoor(open: Boolean) {
        viewModelScope.launch { runCatching { meeting.setDoor(open) }.onSuccess { info -> state.update { it.copy(info = info) } } }
    }

    fun toggleMic() {
        viewModelScope.launch { media.setMicrophone(!state.value.mic).let { now -> state.update { it.copy(mic = now) } } }
    }

    fun toggleCamera() {
        viewModelScope.launch { media.setCamera(!state.value.camera).let { now -> state.update { it.copy(camera = now) } } }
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
            if (endForEveryone && !organising && stage is MeetingStage.InCall) {
                if (runCatching { meeting.endCall(stage.callId) }.getOrNull() == false) {
                    state.update { it.copy(endRefused = true) }
                    return@launch
                }
            }
            polling?.cancel()
            media.leave()
            if (stage is MeetingStage.InCall) runCatching { meeting.leave(stage.callId) }
            if (endForEveryone && organising) runCatching { meeting.end() }
            state.update { it.copy(stage = MeetingStage.Left) }
        }
    }

    override fun onCleared() {
        polling?.cancel()
        // The screen went without Leave (swiped away, Back): out of the
        // call, which must not keep the microphone. The model's own scope
        // is over here.
        val call = (state.value.stage as? MeetingStage.InCall)?.callId ?: return
        MainScope().launch {
            media.leave()
            runCatching { meeting.leave(call) }
        }
    }
}
