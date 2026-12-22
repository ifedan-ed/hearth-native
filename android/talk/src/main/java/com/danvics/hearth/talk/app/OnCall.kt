package com.danvics.hearth.talk.app

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.util.Log
import androidx.core.content.ContextCompat
import com.danvics.hearth.talk.call.CallModel
import com.danvics.hearth.talk.call.CallPhase
import com.danvics.hearth.talk.call.CallVideo
import com.danvics.hearth.talk.model.RoomKind
import com.danvics.hearth.talk.platform.Calls
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

/** A call: started here ([callId] null) or joined. [serial]: each its own. */
data class CallArgs(val roomId: Long, val name: String, val video: Boolean, val callId: Long?, val serial: Long)

/** The call on the screen: its model and what draws its pictures. */
class LiveCall(val args: CallArgs, val model: CallModel, val video: CallVideo) {
    /** The person was asked for the microphone and the camera for this call:
     *  once, whatever happens to the screen meanwhile. */
    var asked = false
}

/**
 * The one call of this process. It belongs to no screen: a rotation, the
 * activity closed or none ever opened (a headset's answer) change nothing
 * about it, so a screen drawn again can never place it again, and hanging
 * up, declining and hold work with Talk not open.
 *
 * Everything that starts or joins a call comes through [dial], [join] or
 * [answer]; nothing else asks Hearth for one. Main thread only.
 */
object OnCall {
    private const val TAG = "talk.calls"
    private val scope = MainScope()

    private val shown = MutableStateFlow<LiveCall?>(null)
    /** The call on the screen, for the moment "Call ended" stands there too. */
    val call: StateFlow<LiveCall?> = shown.asStateFlow()

    private val rested = MutableStateFlow(true)
    /**
     * Whether the call buttons take a press: not during a call, nor until
     * they were left alone for [REST_MS] after one left the screen. The
     * buttons of the chat and of Calls lie under the call's screen, which
     * goes the moment End is pressed: a second press of End, or a cheek or
     * a thumb still on the glass, landed on one of them and called the
     * person straight back. A press meanwhile starts the rest again, so a
     * run of them never outlasts it. The buttons are drawn dimmed.
     */
    val mayDial: StateFlow<Boolean> = rested.asStateFlow()

    /** The call that is not over: over, the screen may still say so. */
    private var current: CallArgs? = null
    val room: Long? get() = current?.roomId
    internal val name: String? get() = current?.name
    internal val serial: Long? get() = current?.serial
    internal val camera: Boolean get() = shown.value?.takeIf { it.args == current }?.model?.ui?.value?.camera == true

    private var serials = 0L
    private var starting: Job? = null
    private var resting: Job? = null

    /** Words to Hearth still on their way (a hang-up, a decline). */
    private var words = 0
    internal val telling: Boolean get() = words > 0

    /** What the signed-in screens run on, kept for a call answered with none. */
    private var parts: TalkParts? = null

    internal fun signedIn(parts: TalkParts) {
        this.parts = parts
    }

    /** The session is over, by the person or by Hearth: so is the call. */
    fun signedOut(context: Context) {
        val app = context.applicationContext
        scope.launch {
            parts = null
            hangUp()
            Calls.signedOut(app)
        }
    }

    /** A press of a call button in the chat or in Calls. */
    fun dial(context: Context, roomId: Long, name: String, video: Boolean): Boolean = begin(context, roomId, name, video, null)

    /** A press of Join: the call going on in a chat. */
    fun join(context: Context, roomId: Long, name: String, video: Boolean, callId: Long): Boolean = begin(context, roomId, name, video, callId)

    private fun begin(context: Context, roomId: Long, name: String, video: Boolean, callId: Long?): Boolean {
        val parts = parts
        if (!rested.value || current != null || parts == null) {
            if (current == null && shown.value == null && !rested.value) rest()
            Log.i(TAG, "a press to call was not taken: ${if (current != null) "in a call" else if (parts == null) "signed out" else "a call just ended"}")
            return false
        }
        // That chat rings here: this is the answer to it.
        Calls.ringing()?.takeIf { it.roomId == roomId }?.let {
            Calls.answer(context, it)
            return true
        }
        Calls.passOver(context)
        val args = CallArgs(roomId, name, video, callId, ++serials)
        Log.i(TAG, if (callId == null) "a call was placed" else "a call was joined")
        current = args
        Calls.outgoing(context, roomId, name, video, args.serial)
        start(context.applicationContext, parts, args)
        return true
    }

    /** The ringing call was answered ([Calls.answer]), wherever that was. */
    internal fun answer(context: Context, roomId: Long, callId: Long, name: String, video: Boolean) {
        val app = context.applicationContext
        val args = CallArgs(roomId, name, video, callId, ++serials)
        // One call at a time: nothing rings during one (Calls.incoming).
        if (current != null) return
        current = args
        val ready = parts
        if (ready != null) return start(app, ready, args)
        // Talk was not open: its core is made for the call.
        Calls.hold(app)
        starting = scope.launch {
            val made = (app as TalkApplication).signedInParts()
            if (current != args) return@launch
            if (made == null) {
                Log.w(TAG, "answered with nobody signed in")
                current = null
                Calls.ended(app)
            } else {
                parts = made
                start(app, made, args)
            }
        }
    }

    private fun start(app: Context, parts: TalkParts, args: CallArgs) {
        resting?.cancel()
        rested.value = false
        Calls.hold(app)
        // The live stream stays while the call lasts, also behind other
        // apps: the call's new keys and its end come on it.
        parts.talk.start()
        words++
        val (engine, video) = parts.newCall()
        val direct = parts.talk.room(args.roomId)?.kind == RoomKind.Direct
        val may = { p: String -> ContextCompat.checkSelfPermission(app, p) == PackageManager.PERMISSION_GRANTED }
        val model = CallModel(
            parts.talk, engine, args.roomId, args.name, args.video, args.callId,
            endsUnanswered = direct, direct = direct, audio = Calls.audio,
            microphone = may(Manifest.permission.RECORD_AUDIO), camera = args.video && may(Manifest.permission.CAMERA),
            onOver = { atOnce -> over(app, args, atOnce) },
            onTold = {
                words--
                parts.talk.stop()
                Calls.told()
            },
        )
        shown.value = LiveCall(args, model, video)
        scope.launch {
            // The other side is in: the system counts the call from now.
            if (model.ui.first { it.phase is CallPhase.Live || it.phase is CallPhase.Ended }.phase is CallPhase.Live) Calls.connected()
        }
    }

    /** The call is over: the system hears it at once, so another may ring;
     *  its screen goes at once or after its last words. */
    private fun over(app: Context, args: CallArgs, atOnce: Boolean) {
        if (current == args) {
            current = null
            Calls.ended(app)
        }
        resting?.cancel()
        resting = scope.launch {
            if (!atOnce) delay(ENDED_SHOWN_MS)
            if (shown.value?.args == args) shown.value = null
            rest()
        }
    }

    /** The call buttons take a press once left alone for [REST_MS]. */
    private fun rest() {
        resting?.cancel()
        resting = scope.launch {
            delay(REST_MS)
            rested.value = true
        }
    }

    /** Hangs up the call there is; false with none. */
    internal fun hangUp(): Boolean {
        val args = current ?: return false
        val live = shown.value?.takeIf { it.args == args }
        if (live != null) {
            live.model.hangUp()
        } else {
            // Answered, its core still being made.
            starting?.cancel()
            current = null
            return false
        }
        return true
    }

    /** An ordinary phone call took the line, or gave it back. */
    internal fun held(on: Boolean) {
        shown.value?.takeIf { it.args == current }?.model?.hold(on)
    }

    /** Tells Hearth of a declined call, with Talk open or not; [done] after. */
    internal fun decline(context: Context, roomId: Long, callId: Long, done: () -> Unit) {
        val app = context.applicationContext
        words++
        scope.launch {
            try {
                val talk = (parts ?: (app as TalkApplication).signedInParts())?.talk ?: return@launch
                // A phone that just woke may have no network for a moment.
                for (wait in listOf(0L, 1_000L, 3_000L)) {
                    delay(wait)
                    if (runCatching { talk.declineCall(roomId, callId) }.onFailure { Log.w(TAG, "decline", it) }.isSuccess) break
                }
            } finally {
                words--
                done()
            }
        }
    }

    /** How long "Call ended", or why, stands before the screen closes. */
    private const val ENDED_SHOWN_MS = 1_500L

    /** How long the call buttons rest once a call's screen has gone, and
     *  after each press in that time. */
    const val REST_MS = 2_500L
}
