package com.danvics.hearth.talk.platform

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.IBinder
import android.telecom.CallAudioState
import android.telecom.Connection
import android.telecom.ConnectionRequest
import android.telecom.ConnectionService
import android.telecom.DisconnectCause
import android.telecom.PhoneAccount
import android.telecom.PhoneAccountHandle
import android.telecom.TelecomManager
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.app.TalkActivity
import com.danvics.hearth.talk.call.RingWatch
import com.danvics.hearth.talk.model.CallInvite
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * Hearth Talk's calls in the system's own call handling (a self-managed
 * ConnectionService): the system knows a call is on (other apps' audio
 * gives way, a cellular call can hold it, Bluetooth headsets answer and
 * hang up), an incoming call rings with the full-screen call notification
 * even on the lock screen, and the call's audio route (speaker, earpiece,
 * headset) is the system's.
 *
 * Calls arrive from the core's call_incoming while the app runs. Ringing
 * a closed app waits on Hearth's call push ([CallPush]). A ring stops by
 * itself after [RingWatch.RING_FOR_MS], and at once on word that the call
 * was answered or declined on another device or is over: the push's, or
 * the live stream's while the app runs (the core's ring_stopped), so a
 * lost push never leaves the phone ringing.
 */
object Calls {
    private const val TAG = "talk.calls"
    private const val ACCOUNT = "hearth-talk"
    const val CHANNEL_RING = "calls"
    private const val CHANNEL_ONGOING = "ongoing"
    private const val RING_ID = 41
    const val ONGOING_ID = 42

    /** What Telecom carries about a call to the connection service. */
    const val EXTRA_ROOM = "talk.call.room"
    const val EXTRA_CALL = "talk.call.id"
    const val EXTRA_VIDEO = "talk.call.video"
    const val EXTRA_NAME = "talk.call.name"

    /**
     * The one extra of the activity's intent that answers a call: the
     * ringing call's own token ([TalkConnection.answerToken]), put there
     * by its notification's Answer. The activity is the launcher's and so
     * open to every app: the call's ids are never read from an intent,
     * only from the call ringing in this process.
     */
    const val EXTRA_ANSWER = "talk.call.answer"

    /** The call the system knows of now (one at a time): ringing, dialing
     *  or live; null once it is over (the lock screen rule reads this). */
    private val current = MutableStateFlow<TalkConnection?>(null)
    val connection: StateFlow<TalkConnection?> = current.asStateFlow()

    /** The ring's own end and its stop on word from elsewhere (one ring at a time). */
    private var rings: RingWatch? = null
    private fun rings(context: Context): RingWatch {
        rings?.let { return it }
        val app = context.applicationContext
        val main = android.os.Handler(android.os.Looper.getMainLooper())
        return RingWatch(
            schedule = { ms, block ->
                val r = Runnable(block)
                main.postDelayed(r, ms)
                val cancel: () -> Unit = { main.removeCallbacks(r) }
                cancel
            },
            stop = { callId -> disconnectRinging(app, callId, DisconnectCause.MISSED) },
        ).also { rings = it }
    }

    /** [callId] rings here from now: it stops by itself in time. */
    internal fun ringing(context: Context, callId: Long) = rings(context).started(callId)

    /**
     * Word that [callId] stops ringing (a push, or the live stream):
     * answered elsewhere when [answered], else missed (over, declined on
     * another device). Nothing when that call does not ring here.
     */
    fun ringStopped(context: Context, callId: Long, answered: Boolean) {
        val ringsHere = current.value?.let { it.callId == callId && it.state == Connection.STATE_RINGING } == true
        if (!ringsHere) return
        rings(context).done()
        disconnectRinging(context, callId, if (answered) DisconnectCause.ANSWERED_ELSEWHERE else DisconnectCause.MISSED)
    }

    /** The ringing call [callId] goes: its notification and the system's call. */
    private fun disconnectRinging(context: Context, callId: Long, cause: Int) {
        stopRinging(context)
        current.value?.takeIf { it.callId == callId && it.state == Connection.STATE_RINGING }?.let {
            it.setDisconnected(DisconnectCause(cause))
            it.destroy()
        }
    }

    private fun handle(context: Context) = PhoneAccountHandle(ComponentName(context, TalkConnectionService::class.java), ACCOUNT)

    /** Registers the app's phone account (once per start; the system keeps it). */
    fun register(context: Context) {
        val telecom = context.getSystemService(TelecomManager::class.java) ?: return
        val account = PhoneAccount.builder(handle(context), context.getString(R.string.app_name))
            .setCapabilities(PhoneAccount.CAPABILITY_SELF_MANAGED or PhoneAccount.CAPABILITY_VIDEO_CALLING or PhoneAccount.CAPABILITY_SUPPORTS_VIDEO_CALLING)
            .addSupportedUriScheme(SCHEME)
            .build()
        runCatching { telecom.registerPhoneAccount(account) }.onFailure { Log.w(TAG, "register", it) }
        channels(context)
    }

    /** Tells the system a call is starting from here. */
    fun outgoing(context: Context, roomId: Long, name: String, video: Boolean) {
        val telecom = context.getSystemService(TelecomManager::class.java) ?: return
        val extras = Bundle().apply {
            putParcelable(TelecomManager.EXTRA_PHONE_ACCOUNT_HANDLE, handle(context))
            putBundle(TelecomManager.EXTRA_OUTGOING_CALL_EXTRAS, Bundle().apply { putString(EXTRA_NAME, name); putBoolean(EXTRA_VIDEO, video) })
            if (video) putInt(TelecomManager.EXTRA_START_CALL_WITH_VIDEO_STATE, android.telecom.VideoProfile.STATE_BIDIRECTIONAL)
        }
        if (!may(context, android.Manifest.permission.MANAGE_OWN_CALLS)) return
        try {
            telecom.placeCall(Uri.fromParts(SCHEME, roomId.toString(), null), extras)
        } catch (e: SecurityException) {
            Log.w(TAG, "placeCall", e)
        }
    }

    /** Tells the system a call is ringing (the core's call_incoming). */
    fun incoming(context: Context, invite: CallInvite) {
        // One call at a time: never over a call this device is dialing or
        // in (the core already leaves out calls this person or device
        // started; a push could still arrive for one).
        if (current.value != null) return
        val telecom = context.getSystemService(TelecomManager::class.java) ?: return
        val extras = Bundle().apply {
            putParcelable(TelecomManager.EXTRA_PHONE_ACCOUNT_HANDLE, handle(context))
            putBundle(TelecomManager.EXTRA_INCOMING_CALL_EXTRAS, Bundle().apply {
                putLong(EXTRA_ROOM, invite.roomId); putLong(EXTRA_CALL, invite.callId)
                putString(EXTRA_NAME, invite.callerName); putBoolean(EXTRA_VIDEO, invite.video)
            })
        }
        if (!may(context, android.Manifest.permission.MANAGE_OWN_CALLS)) return
        try {
            telecom.addNewIncomingCall(handle(context), extras)
        } catch (e: SecurityException) {
            Log.w(TAG, "addNewIncomingCall", e)
        }
    }

    /**
     * Answer on the ringing call's notification, as the activity's intent
     * brought it: taken only when [token] is the token of the call ringing
     * now. The call's room, id and video come from that call. Anything
     * else (another app's intent, an intent read again after the call was
     * answered or ended) does nothing. True when the call was answered.
     */
    fun answer(context: Context, token: String?): Boolean {
        val c = current.value?.takeIf { it.state == Connection.STATE_RINGING } ?: return false
        if (!AnswerToken.matches(token, c.answerToken)) return false
        stopRinging(context)
        c.setActive()
        requests.value = Request.Answer(c.roomId, c.callId, c.name, c.video)
        return true
    }

    /** The call is connected (the screen's model reached Live): the
     *  system marks it active and the foreground service holds it. */
    fun active(context: Context) {
        current.value?.setActive()
        context.startForegroundService(Intent(context, CallService::class.java))
    }

    /** The call is over: the system and the ongoing notification let go. */
    fun ended(context: Context) {
        current.value?.let {
            it.setDisconnected(DisconnectCause(DisconnectCause.LOCAL))
            it.destroy()
        }
        current.value = null
        context.getSystemService(NotificationManager::class.java)?.cancel(RING_ID)
        context.stopService(Intent(context, CallService::class.java))
    }

    /** The speaker on or off (the call's audio route). */
    @Suppress("DEPRECATION")
    fun speaker(on: Boolean) {
        current.value?.setAudioRoute(if (on) CallAudioState.ROUTE_SPEAKER else CallAudioState.ROUTE_WIRED_OR_EARPIECE)
    }

    /** [c] is over (declined, missed, answered elsewhere, ended): no
     *  longer the system's call. */
    internal fun gone(c: TalkConnection) {
        current.compareAndSet(c, null)
    }

    internal fun created(c: TalkConnection) {
        current.value?.takeIf { it !== c }?.let { it.setDisconnected(DisconnectCause(DisconnectCause.CANCELED)); it.destroy() }
        current.value = c
    }

    /** The full-screen call notification of a ringing call: Answer and Decline. */
    internal fun ring(context: Context, c: TalkConnection) {
        // Opening shows the app; Answer also carries the call's token,
        // which only this process knows (Calls.answer).
        val open = { answer: Boolean, code: Int ->
            val intent = Intent(context, TalkActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
            if (answer) intent.putExtra(EXTRA_ANSWER, c.answerToken)
            PendingIntent.getActivity(context, code, intent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        }
        val decline = PendingIntent.getService(
            context, 3, Intent(context, CallService::class.java).setAction(CallService.DECLINE),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val person = androidx.core.app.Person.Builder().setName(c.name).setImportant(true).build()
        val n = NotificationCompat.Builder(context, CHANNEL_RING)
            .setSmallIcon(R.drawable.ic_call)
            .setContentTitle(c.name)
            .setContentText(context.getString(if (c.video) R.string.incoming_video_call else R.string.incoming_call))
            .setCategory(NotificationCompat.CATEGORY_CALL)
            .setPriority(NotificationCompat.PRIORITY_MAX)
            .setOngoing(true)
            .setFullScreenIntent(open(false, 1), true)
            .setStyle(NotificationCompat.CallStyle.forIncomingCall(person, decline, open(true, 2)).setIsVideo(c.video))
            .build()
        // Without notifications allowed, the system's own call screen is
        // all there is (the self-managed call still rings through Telecom).
        if (may(context, android.Manifest.permission.POST_NOTIFICATIONS)) {
            context.getSystemService(NotificationManager::class.java)?.notify(RING_ID, n)
        }
    }

    /** The ringing call's notification goes (answered or declined), and
     *  its timer with it. */
    fun stopRinging(context: Context) {
        rings?.done()
        context.getSystemService(NotificationManager::class.java)?.cancel(RING_ID)
    }

    /** The ongoing call's notification (the foreground service's). */
    internal fun ongoing(context: Context): Notification {
        val c = current.value
        val open = PendingIntent.getActivity(
            context, 4, Intent(context, TalkActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE,
        )
        val hangUp = PendingIntent.getService(
            context, 5, Intent(context, CallService::class.java).setAction(CallService.HANG_UP), PendingIntent.FLAG_IMMUTABLE,
        )
        val person = androidx.core.app.Person.Builder().setName(c?.name ?: context.getString(R.string.app_name)).build()
        return NotificationCompat.Builder(context, CHANNEL_ONGOING)
            .setSmallIcon(R.drawable.ic_call)
            .setContentTitle(context.getString(R.string.ongoing_call))
            .setContentIntent(open)
            .setOngoing(true)
            .setCategory(NotificationCompat.CATEGORY_CALL)
            .setStyle(NotificationCompat.CallStyle.forOngoingCall(person, hangUp))
            .build()
    }

    private fun channels(context: Context) {
        val nm = context.getSystemService(NotificationManager::class.java) ?: return
        nm.createNotificationChannel(NotificationChannel(CHANNEL_RING, context.getString(R.string.calls_channel), NotificationManager.IMPORTANCE_HIGH))
        nm.createNotificationChannel(NotificationChannel(CHANNEL_ONGOING, context.getString(R.string.ongoing_call), NotificationManager.IMPORTANCE_LOW))
    }

    /** Whether the app holds [permission] (MANAGE_OWN_CALLS is granted at
     *  install; notifications are the person's choice). */
    private fun may(context: Context, permission: String) =
        androidx.core.content.ContextCompat.checkSelfPermission(context, permission) == android.content.pm.PackageManager.PERMISSION_GRANTED

    /** The URI scheme of Talk's calls in the system's call log ("talk:<room>"). */
    private const val SCHEME = "talk"

    /** What the screens hear from the system's side of a call. */
    val requests = MutableStateFlow<Request?>(null)

    /** The system asked for something the call screen must do. */
    sealed interface Request {
        /** Answer from a headset, a watch, or the notification. */
        data class Answer(val roomId: Long, val callId: Long, val name: String, val video: Boolean) : Request
        /** Hang up (a headset, the ongoing notification). */
        data object HangUp : Request
        /** Declined before it was answered. */
        data class Decline(val roomId: Long, val callId: Long) : Request
    }
}

/**
 * Whether an Answer intent's token is the ringing call's: both present
 * and equal (compared in constant time).
 */
internal object AnswerToken {
    fun matches(offered: String?, ringing: String?): Boolean =
        !offered.isNullOrEmpty() && !ringing.isNullOrEmpty() &&
            java.security.MessageDigest.isEqual(offered.toByteArray(), ringing.toByteArray())
}

/** One call as the system sees it. */
class TalkConnection(
    private val context: Context,
    val roomId: Long,
    val callId: Long,
    val name: String,
    val video: Boolean,
) : Connection() {
    /** What this call's Answer intent must carry: random, made with the
     *  call, kept in memory only. */
    val answerToken: String = java.util.UUID.randomUUID().toString()

    init {
        connectionProperties = PROPERTY_SELF_MANAGED
        audioModeIsVoip = true
        setCallerDisplayName(name, TelecomManager.PRESENTATION_ALLOWED)
        setAddress(Uri.fromParts("talk", roomId.toString(), null), TelecomManager.PRESENTATION_ALLOWED)
        videoState = if (video) android.telecom.VideoProfile.STATE_BIDIRECTIONAL else android.telecom.VideoProfile.STATE_AUDIO_ONLY
    }

    /** Over, however it ended: the app's record of the call goes with it. */
    override fun onStateChanged(state: Int) {
        if (state == STATE_DISCONNECTED) Calls.gone(this)
    }

    override fun onShowIncomingCallUi() = Calls.ring(context, this)

    override fun onAnswer() {
        Calls.stopRinging(context)
        Calls.requests.value = Calls.Request.Answer(roomId, callId, name, video)
    }

    override fun onAnswer(videoState: Int) = onAnswer()

    override fun onReject() {
        Calls.stopRinging(context)
        Calls.requests.value = Calls.Request.Decline(roomId, callId)
        setDisconnected(DisconnectCause(DisconnectCause.REJECTED))
        destroy()
    }

    override fun onDisconnect() {
        Calls.requests.value = Calls.Request.HangUp
    }

    override fun onAbort() = onDisconnect()
}

/** The system's door to Talk's calls (TelecomManager binds it). */
class TalkConnectionService : ConnectionService() {
    override fun onCreateOutgoingConnection(account: PhoneAccountHandle?, request: ConnectionRequest): Connection {
        val extras = request.extras ?: Bundle.EMPTY
        val room = request.address?.schemeSpecificPart?.toLongOrNull() ?: 0
        return TalkConnection(applicationContext, room, 0, extras.getString(Calls.EXTRA_NAME).orEmpty(), extras.getBoolean(Calls.EXTRA_VIDEO))
            .also { it.setDialing(); Calls.created(it) }
    }

    override fun onCreateIncomingConnection(account: PhoneAccountHandle?, request: ConnectionRequest): Connection {
        val x = request.extras?.getBundle(TelecomManager.EXTRA_INCOMING_CALL_EXTRAS) ?: request.extras ?: Bundle.EMPTY
        return TalkConnection(applicationContext, x.getLong(Calls.EXTRA_ROOM), x.getLong(Calls.EXTRA_CALL), x.getString(Calls.EXTRA_NAME).orEmpty(), x.getBoolean(Calls.EXTRA_VIDEO))
            .also { it.setRinging(); Calls.created(it); Calls.ringing(applicationContext, it.callId) }
    }

    override fun onCreateOutgoingConnectionFailed(account: PhoneAccountHandle?, request: ConnectionRequest?) {
        Log.w("talk.calls", "the system refused the outgoing call")
    }

    override fun onCreateIncomingConnectionFailed(account: PhoneAccountHandle?, request: ConnectionRequest?) {
        Log.w("talk.calls", "the system refused the incoming call")
    }
}

/**
 * The call's foreground service (type phoneCall): keeps the microphone
 * and camera while the call is behind other apps, with the ongoing call's
 * notification (Hang up). Its actions come from the notifications.
 */
class CallService : Service() {
    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            HANG_UP -> Calls.requests.value = Calls.Request.HangUp
            DECLINE -> Calls.connection.value?.onReject()
            else -> ServiceCompat.startForeground(
                this, Calls.ONGOING_ID, Calls.ongoing(this),
                if (Build.VERSION.SDK_INT >= 30) ServiceInfo.FOREGROUND_SERVICE_TYPE_PHONE_CALL else 0,
            )
        }
        return START_NOT_STICKY
    }

    override fun onBind(intent: Intent?): IBinder? = null

    companion object {
        const val HANG_UP = "talk.call.hangup"
        const val DECLINE = "talk.call.decline"
    }
}

/**
 * Hearth's call pushes (a high-priority FCM data message straight from
 * Hearth, talk-voip): what rings a closed app. Two doors, both for the
 * FirebaseMessagingService once the app has Firebase (the person's FCM
 * set-up waits on Maintainer; nothing calls them in the app yet):
 *
 * - [tokenChanged]: the FCM token, kept and given to Hearth at every
 *   sign-in (TalkRoot) and whenever it changes;
 * - [received]: a push's data map as JSON. The core reads it (call_push):
 *   Ring rings through the system's call handling, as a call heard on the
 *   live stream does, and answering joins it; Answered (on another device)
 *   or End stops the ringing.
 */
object CallPush {
    private const val PREFS = "push"
    private const val TOKEN = "fcm"

    /** The FCM token Hearth knows this device by, if any. */
    fun token(context: Context): String? = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(TOKEN, null)

    /** A new FCM token: kept; the signed-in Talk registers it (TalkRoot). */
    fun tokenChanged(context: Context, token: String) {
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putString(TOKEN, token).apply()
        tokens.value = token
    }

    /** The token as it changes, for the signed-in Talk to register. */
    val tokens = MutableStateFlow<String?>(null)

    /** A push's data as JSON; false when it is no call push. */
    fun received(context: Context, payload: String): Boolean {
        val p = com.danvics.hearth.core.callPush(payload) ?: return false
        when (p.state) {
            com.danvics.hearth.core.CallPushState.RING ->
                Calls.incoming(context, CallInvite(p.callId, p.roomId, 0, p.callerName, p.video))
            com.danvics.hearth.core.CallPushState.ANSWERED, com.danvics.hearth.core.CallPushState.END ->
                Calls.ringStopped(context, p.callId, answered = p.state == com.danvics.hearth.core.CallPushState.ANSWERED)
        }
        return true
    }
}
