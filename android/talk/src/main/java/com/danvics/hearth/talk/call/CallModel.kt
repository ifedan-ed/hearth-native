package com.danvics.hearth.talk.call

import com.danvics.hearth.core.breakoutSaid
import com.danvics.hearth.talk.model.CallJoin
import com.danvics.hearth.talk.model.TalkEvent
import com.danvics.hearth.talk.model.TalkService
import com.danvics.hearth.talk.model.said
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.plus
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

/**
 * The media side of a call, behind the screen's model: LiveKit in the app
 * (LiveKitEngine), stills in the test builds (the sample calls). The
 * engine connects with what Hearth gave ([CallJoin]: the address, the
 * token, the call's key) and switches the person's microphone and camera.
 * Where the sound goes is the phone's ([CallAudioSwitch]).
 */
interface CallEngine {
    /** Publishes only the devices still chosen when the ticket arrives. */
    suspend fun connect(join: CallJoin, microphone: Boolean, video: Boolean)
    /** The microphone on or off; whether it is on then (it may not start,
     *  or not turn off). */
    suspend fun setMicrophone(on: Boolean): Boolean
    /** The camera on or off; whether it is on then: another app may hold
     *  it, or the person not allow it, or it may not turn off. */
    suspend fun setCamera(on: Boolean): Boolean
    fun flipCamera()
    /** Shares this phone's screen; whether it is shared then. */
    suspend fun shareScreen(consent: ScreenConsent): Boolean
    /** At once: nothing of the screen is sent after it. */
    fun stopSharing()
    /** The screen is being shared; the system can end that by itself. */
    val sharing: StateFlow<Boolean>
    /** The screens others in the room share, by LiveKit's track ids. */
    val shares: StateFlow<Set<String>>
    /** On hold: nothing is heard or sent, whatever the switches say; off
     *  hold, as they say. */
    fun setHeld(held: Boolean)
    /** The call's key changed (someone joined or left): the frames' new key. */
    fun rekey(key: ByteArray, index: Int)
    /** Whether the other side's video is coming. */
    val remoteVideo: StateFlow<Boolean>
    /** Everyone else in the call, in LiveKit's order (a group call's grid). */
    val people: StateFlow<List<CallPerson>>
    /** LiveKit is mending the connection (its own word). */
    val reconnecting: StateFlow<Boolean>
    /** The bytes the call received so far (media and the server's
     *  reports), or null while nothing is expected: [StallWatch]. */
    suspend fun receivedBytes(): Long?
    /** Called when the connection is gone for good and not by [leave]:
     *  LiveKit gave up mending it, the room closed, or the person joined
     *  from another device. Set by the call's model. */
    var onLost: () -> Unit
    /** Called when the camera could not start (another app holds it, or it
     *  is not allowed): the call goes on without it. Set by the call's model. */
    var onCameraFailed: () -> Unit
    suspend fun leave()
    /** Moves to another of the call's LiveKit rooms (a breakout room, or
     *  back to the main room): a new connection with the same key, the
     *  microphone and camera as they are. */
    suspend fun move(url: String, token: String)
    /** Sends a packet to the room on a data channel topic, or to one in it. */
    suspend fun send(data: ByteArray, topic: String, to: String? = null)
    /** Of those in the room but [asker], this phone came in first, so it
     *  hands over what the room shares (the web's call/board.ts, keeper). */
    fun first(asker: String): Boolean
    /** The room's data packets, as they come. */
    val received: Flow<CallPacket>
}

/** Where a call's sound can go. */
enum class CallRoute { Earpiece, Speaker, Bluetooth, Headset }

/** Where it goes now, where it could, and the Bluetooth device's name when
 *  the phone gives it. */
data class CallAudio(val route: CallRoute, val available: List<CallRoute>, val bluetooth: String? = null)

/** The phone's own switching of a call's sound (the system's call service). */
interface CallAudioSwitch {
    /** Null until the system has said. */
    val now: StateFlow<CallAudio?>
    fun select(route: CallRoute)
    /** The speaker, unless a headset or the car has the sound. */
    fun preferSpeaker()
}

/** A data packet from the room. [from] is its sender's identity as LiveKit's
 *  server writes it on every packet of someone in the call, whatever their
 *  device says. Null for those the server names nobody on: Hearth's own, and
 *  a host's hidden broadcast relay (Hearth gives only hosts a hidden place). */
class CallPacket(val topic: String, val data: ByteArray, val from: String? = null)

/** The data channel topics of a call (Hearth's call/breakouts.ts, board.ts). */
object CallTopic {
    const val BREAKOUTS = "hearth.breakouts"
    const val SAY = "hearth.say"
    const val BOARD = "hearth.board"
}

/** Where the call stands. */
sealed interface CallPhase {
    /** Asking Hearth and connecting. */
    data object Connecting : CallPhase
    /** In the call, waiting for someone else to join (as the iPhone's
     *  "Calling"); a call started here rings meanwhile ([CallUi.ringing]). */
    data object Calling : CallPhase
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
    /** The phone's routes, once the system has said. */
    val audio: CallAudio? = null,
    /** On hold for an ordinary phone call. */
    val held: Boolean = false,
    val frontCamera: Boolean = true,
    /** This phone's screen is shared with the call. */
    val sharing: Boolean = false,
    /** The screen could not be shared, though the person agreed; until the
     *  next try. */
    val shareFailed: Boolean = false,
    val elapsedS: Long = 0,
    /** Said in place of the time: LiveKit mending the connection, or
     *  nothing received for a few seconds ([StallWatch]). */
    val reconnecting: Boolean = false,
    /** Everyone else, in the grid's order ([CallGrid.arrange]). */
    val people: List<CallPerson> = emptyList(),
    /** The breakout room this device is in (0: the main room), and when the
     *  host's timer brings everyone back (Unix ms). */
    val breakoutRoom: Int = 0,
    val breakoutEndsMs: Long? = null,
    /** The host's latest broadcast, until dismissed. */
    val said: String? = null,
    /** The caller's ringback plays: started here, nobody in yet, not rung out. */
    val ringing: Boolean = false,
    /** End for everyone is offered: this person hosts a group's call
     *  (Hearth's plan says so) and Hearth has not refused it. */
    val mayEndForEveryone: Boolean = false,
    /** What Hearth or the phone did not do (End for everyone, a mute, the
     *  camera off), said once ("": Hearth out of reach). */
    val problem: String? = null,
    /** Ended by this person's own press (hang up, End for everyone): the
     *  screen closes at once; otherwise it says why for a moment first. */
    val endedHere: Boolean = false,
)

/**
 * One call, started here or answered ([callId] given). The system knows of
 * it through the platform's call service (ConnectionService), which the
 * owner ([com.danvics.hearth.talk.app.OnCall]) tells; this model talks to
 * Hearth and the engine only. It belongs to the process, not to a screen: a
 * call answered on a headset has none, and one swiped away has none left.
 */
class CallModel(
    private val talk: TalkService,
    private val engine: CallEngine,
    roomId: Long,
    name: String,
    video: Boolean,
    private val callId: Long?,
    private val clock: () -> Long = System::currentTimeMillis,
    /** A direct chat's call ends by itself when nobody answers within
     *  [ringForMs], as the web's; a group's stays open for whoever comes. */
    private val endsUnanswered: Boolean = false,
    /** How long a call started here rings (the web's RING_FOR). */
    private val ringForMs: Long = RING_FOR_MS,
    /** A direct chat's call: hanging up ends it for both already, so End
     *  for everyone is never offered. */
    private val direct: Boolean = false,
    private val audio: CallAudioSwitch,
    /** What the call starts with: neither without the person's permission. */
    microphone: Boolean = true,
    camera: Boolean = video,
    /** The call is over, told at once: [atOnce] when its screen has nothing
     *  to say about it (the person's own press). */
    private val onOver: (atOnce: Boolean) -> Unit = {},
    /** Hearth has heard of it, or need not: the process may go. */
    private val onTold: () -> Unit = {},
) {
    private val state = MutableStateFlow(CallUi(roomId, name, video, microphone = microphone, camera = camera, audio = audio.now.value))
    val ui: StateFlow<CallUi> = state.asStateFlow()
    /** Whether the other side's video is coming (else their photo shows). */
    val remoteVideo: StateFlow<Boolean> get() = engine.remoteVideo
    // The subscriptions, clocks and moves end with the call. Only the
    // ticket request must survive a hang-up so we can return it.
    private val whole = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val active = whole + SupervisorJob(whole.coroutineContext[Job])
    private var join: CallJoin? = null
    private val stall = StallWatch()
    private var stalled = false
    /** The room's whiteboard. */
    val board = BoardModel(
        active, send = { data, to -> engine.send(data, CallTopic.BOARD, to) }, keeps = engine::first,
        keep = { board, picture, saved -> talk.saveBoard(roomId, board, picture, saved) },
    )
    /** The others' shared screens already known: a track is new once, also
     *  after a reconnect. */
    private val knownShares = HashSet<String>()
    private var following: Job? = null
    private var timer: Job? = null
    /** Asking Hearth for the call. */
    private var ticket: Job? = null
    /** Hearth refused End for everyone (403): not offered again. */
    private var endRefused = false

    init {
        active.launch {
            audio.now.collect { a -> if (a != null) state.update { it.copy(audio = a, speaker = a.route == CallRoute.Speaker) } }
        }
        if (video) audio.preferSpeaker()
        // A call LiveKit lost is over on this screen too; it once stayed
        // "live", its clock counting, with no sound. Not a hang-up: the
        // call may go on for the others, or on the person's other device.
        engine.onLost = { active.launch { end(null) } }
        // A camera that cannot start is shown off; the call goes on.
        engine.onCameraFailed = { state.update { it.copy(camera = false) } }
        active.launch {
            engine.people.collect { people ->
                state.update { it.copy(people = CallGrid.arrange(it.people.map(CallPerson::id), people)) }
                // Someone else came in: the call is live from now, and its
                // ring is over (also if they leave again).
                if (people.isNotEmpty() && state.value.phase is CallPhase.Calling) goLive()
            }
        }
        active.launch { engine.reconnecting.collect { say() } }
        active.launch { engine.sharing.collect { on -> state.update { it.copy(sharing = on) } } }
        // The newest shows: a screen someone starts to share takes the
        // board's place here.
        active.launch { engine.shares.collect { now -> if (knownShares.addAll(now)) board.hide() } }
        active.launch {
            talk.events.collect { e ->
                when (e) {
                    is TalkEvent.CallKey -> if (e.callId == join?.callId) engine.rekey(e.key, e.keyIndex)
                    is TalkEvent.CallChanged -> if (e.callId == (join?.callId ?: callId) && !e.active) end(null)
                    else -> Unit
                }
            }
        }
        active.launch { engine.received.collect { received(it) } }
        ticket = whole.launch { requestTicket() }
    }

    /** A packet from the room's data channel. */
    private fun received(p: CallPacket) {
        when (p.topic) {
            CallTopic.BREAKOUTS -> refollow()
            CallTopic.BOARD -> board.received(p.data, p.from)
            // Only a host's relay (never someone in the room) broadcasts.
            CallTopic.SAY -> if (p.from == null) breakoutSaid(p.data)?.let { t -> state.update { it.copy(said = t) } }
        }
    }

    /** Follows the plan again after any reading under way: two moves never overlap. */
    private fun refollow(): Job {
        val before = following
        return active.launch {
            before?.join()
            followBreakouts()
        }.also { following = it }
    }

    /**
     * Reads the plan and moves into the room Hearth places this person in
     * (back to the main room once closed); a new room's board starts empty
     * and is asked of the room. At the timer's end the plan is read again
     * (Hearth closes the rooms then).
     */
    suspend fun followBreakouts() {
        val j = join ?: return
        if (state.value.phase is CallPhase.Ended) return
        val plan = runCatching { talk.breakouts(j.roomId, j.callId) }.getOrNull() ?: return
        if (state.value.phase is CallPhase.Ended) return
        val ends = if (plan.open) plan.endsAtMs else null
        state.update { it.copy(breakoutEndsMs = ends, mayEndForEveryone = plan.host && !direct && !endRefused) }
        timer?.cancel()
        if (ends != null) {
            timer = active.launch {
                delay((ends - clock()).coerceAtLeast(0) + 500)
                refollow()
            }
        }
        val target = if (plan.open) plan.room else 0
        if (target == state.value.breakoutRoom) return
        val (url, token) = runCatching { talk.breakoutJoin(j.roomId, j.callId, target) }.getOrNull() ?: return
        if (state.value.phase is CallPhase.Ended) return
        if (runCatching { engine.move(url, token) }.isFailure) return
        if (state.value.phase is CallPhase.Ended) return
        state.update { it.copy(breakoutRoom = target) }
        board.enter(anew = true)
    }

    fun problemSaid() = state.update { it.copy(problem = null) }

    /** Takes the broadcast off the screen. */
    fun dismissSaid() = state.update { it.copy(said = null) }

    /** Hang up can be pressed before Hearth gives us the call id. In that
     *  case, tell Hearth as soon as it does, without opening the devices. */
    private suspend fun requestTicket() {
        val s = state.value
        if (s.phase is CallPhase.Ended) return
        val j = try {
            if (callId != null) talk.joinCall(s.roomId, callId) else talk.startCall(s.roomId, s.video)
        } catch (e: Exception) {
            if (e is kotlinx.coroutines.CancellationException) throw e
            end(e.said())
            return
        }
        if (state.value.phase is CallPhase.Ended) {
            if (state.value.endedHere) talk.hangUpCall(j.callId) else talk.leftCall(j.callId)
            return
        }
        join = j
        active.launch { connect(j) }
    }

    private suspend fun connect(j: CallJoin) {
        try {
            val choice = state.value
            engine.connect(j, microphone = choice.microphone, video = choice.camera)
            if (state.value.phase is CallPhase.Ended) return
            if (engine.people.value.isNotEmpty()) {
                goLive()
            } else {
                val outgoing = callId == null
                state.update { it.copy(phase = CallPhase.Calling, ringing = outgoing) }
                if (outgoing) ringOut()
            }
            board.enter(anew = false)
            if (state.value.phase is CallPhase.Ended) return
            refollow()
            active.launch {
                while (state.value.phase !is CallPhase.Ended) {
                    checkMedia()
                    delay(StallWatch.POLL_MS)
                }
            }
        } catch (e: Exception) {
            if (e is kotlinx.coroutines.CancellationException) throw e
            end(e.said())
        }
    }

    /** Live from now: the clock counts, the ring is over. */
    private fun goLive() {
        ringTimer?.cancel()
        state.update { it.copy(phase = CallPhase.Live(clock()), ringing = false) }
        active.launch {
            while (true) {
                val live = state.value.phase as? CallPhase.Live ?: break
                state.update { it.copy(elapsedS = (clock() - live.sinceMs) / 1000) }
                delay(1000)
            }
        }
    }

    private var ringTimer: Job? = null

    /** The ring's own end: after [ringForMs] with nobody in, the tone
     *  stops, and a direct chat's call ends ("No answer"). */
    private fun ringOut() {
        ringTimer = active.launch {
            delay(ringForMs)
            if (state.value.phase !is CallPhase.Calling) return@launch
            state.update { it.copy(ringing = false) }
            if (endsUnanswered) end(NO_ANSWER, hungUp = true)
        }
    }

    /** One sample of what the call received ([StallWatch]). */
    internal suspend fun checkMedia() {
        stalled = stall.sample(engine.receivedBytes(), clock())
        say()
    }

    private fun say() {
        if (state.value.phase is CallPhase.Ended) return
        val now = engine.reconnecting.value || stalled
        if (state.value.reconnecting != now) state.update { it.copy(reconnecting = now) }
    }

    fun toggleMicrophone() = setMicrophone(!state.value.microphone)

    /** Before the call is joined this chooses what it starts with; after,
     *  the screen shows what the microphone then is. */
    fun setMicrophone(on: Boolean) {
        if (state.value.phase is CallPhase.Ended) return
        if (join == null) state.update { it.copy(microphone = on) }
        else active.launch {
            val now = engine.setMicrophone(on)
            state.update { it.copy(microphone = now, problem = if (now && !on) NOT_MUTED else it.problem) }
        }
    }

    fun toggleCamera() = setCamera(!state.value.camera)

    /** As the microphone: shown on once it is, not when it was asked for. */
    fun setCamera(on: Boolean) {
        if (state.value.phase is CallPhase.Ended) return
        if (join == null) state.update { it.copy(camera = on) }
        else active.launch {
            val now = engine.setCamera(on)
            state.update { it.copy(camera = now, problem = if (now && !on) CAMERA_STILL_ON else it.problem) }
        }
    }

    /** The speaker, or back to the headset or the earpiece. */
    fun toggleSpeaker() {
        val s = state.value
        val rest = if (s.audio?.available?.contains(CallRoute.Headset) == true) CallRoute.Headset else CallRoute.Earpiece
        route(if (s.speaker) rest else CallRoute.Speaker)
    }

    /** The sound goes to [route]; the screen follows the system's word. */
    fun route(route: CallRoute) {
        if (state.value.phase is CallPhase.Ended) return
        audio.select(route)
    }

    /** The person agreed to the system's question ([ScreenConsent]). */
    fun shareScreen(consent: ScreenConsent) {
        if (state.value.phase is CallPhase.Ended || state.value.held || join == null) return
        state.update { it.copy(shareFailed = false) }
        active.launch { engine.shareScreen(consent).let { now -> state.update { it.copy(shareFailed = !now) } } }
    }

    fun stopSharing() = engine.stopSharing()

    /** On hold while an ordinary phone call is on, and off it again. A
     *  shared screen is not taken up again by itself: it would show the
     *  other call. */
    fun hold(on: Boolean) {
        if (state.value.phase is CallPhase.Ended || state.value.held == on) return
        if (on) engine.stopSharing()
        engine.setHeld(on)
        state.update { it.copy(held = on) }
    }

    fun flipCamera() {
        if (state.value.phase is CallPhase.Ended || join == null) return
        engine.flipCamera()
        state.update { it.copy(frontCamera = !it.frontCamera) }
    }

    /** The person hangs up: Hearth is told, so the call is over for the
     *  other side of a direct chat at once. */
    fun hangUp() {
        active.launch { end(null, hungUp = true) }
    }

    /** A host's End for everyone (Hearth's talk-call-end): the call is over
     *  for all in it, every breakout room too, and Hearth tells them. A
     *  refusal (403) takes the button away; a failure leaves the call on
     *  and is said. */
    fun endForEveryone() {
        val j = join ?: return
        active.launch {
            val ended = try {
                talk.endCall(j.roomId, j.callId)
            } catch (e: Exception) {
                if (e is kotlinx.coroutines.CancellationException) throw e
                state.update { it.copy(problem = e.said()) }
                return@launch
            }
            if (ended) {
                end(null, endedHere = true)
            } else {
                endRefused = true
                state.update { it.copy(mayEndForEveryone = false) }
            }
        }
    }

    /** Ends the call on this screen. [hungUp]: by the person's own press,
     *  which Hearth is told; otherwise the call ended, failed or was lost,
     *  and only this device is out of it. [endedHere]: this person ended
     *  it for everyone (Hearth knows already). */
    private suspend fun end(problem: String?, hungUp: Boolean = false, endedHere: Boolean = false) {
        if (state.value.phase is CallPhase.Ended) return
        state.update {
            it.copy(phase = CallPhase.Ended(problem), reconnecting = false, ringing = false, endedHere = hungUp || endedHere, sharing = false)
        }
        // Before Hearth is told, which may take two seconds.
        engine.stopSharing()
        onOver(state.value.endedHere && problem.isNullOrEmpty())
        active.cancel()
        engine.onLost = {}
        engine.onCameraFailed = {}
        val joined = join
        join = null
        // Hearth hears a hang-up before LiveKit hears this phone go (its
        // answer waited for, up to two seconds): in a direct chat the other
        // side then gets the call over, not LiveKit's word that this side
        // went (which had it wait for this one).
        // The timer can be the job ending the call. Cancelling it must
        // never interrupt the bounded leave or the engine's release.
        withContext(NonCancellable) {
            try {
                if (hungUp) joined?.let { talk.hangUpCall(it.callId) }
            } finally {
                told()
                runCatching { engine.leave() }
                if (!hungUp) joined?.let { talk.leftCall(it.callId) }
            }
        }
    }

    /** Says that Hearth knows ([onTold]): with the ticket still coming, once
     *  it came and went back, or did not come for a while. */
    private fun told() {
        val coming = ticket?.takeIf { it.isActive } ?: return onTold()
        whole.launch {
            withTimeoutOrNull(TICKET_WAIT_MS) { coming.join() }
            onTold()
        }
    }

    companion object {
        private const val TICKET_WAIT_MS = 5_000L

        /** How long a call started here rings before it is unanswered. */
        const val RING_FOR_MS = 45_000L
        /** Why a direct call nobody answered ended. */
        const val NO_ANSWER = "No answer"
        /** Said when the microphone could not be turned off. */
        const val NOT_MUTED = "Could not mute"
        /** Said when the camera could not be turned off. */
        const val CAMERA_STILL_ON = "Could not turn the camera off"

        /** "12:48", "1:02:05": a call's length as the screen shows it. */
        fun duration(s: Long): String =
            if (s >= 3600) "%d:%02d:%02d".format(s / 3600, s / 60 % 60, s % 60) else "%d:%02d".format(s / 60, s % 60)
    }
}
