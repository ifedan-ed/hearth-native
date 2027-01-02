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
import android.content.pm.PackageManager
import android.media.AudioAttributes
import android.media.RingtoneManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.IBinder
import android.os.SystemClock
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
import com.danvics.hearth.talk.app.OnCall
import com.danvics.hearth.talk.app.TalkActivity
import com.danvics.hearth.talk.call.CallAudio
import com.danvics.hearth.talk.call.CallAudioSwitch
import com.danvics.hearth.talk.call.CallRoute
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
 *
 * What the person asks of the system's side (answer, decline, hang up,
 * hold, from the notification, a headset or the car) goes straight to the
 * call itself ([OnCall]), which lives in the process: nothing is left
 * lying for a screen to read later, where a hang-up once waited for, and
 * ended, the next call.
 */
object Calls {
    private const val TAG = "talk.calls"
    private const val ACCOUNT = "hearth-talk"
    /** The ring's channel. A channel's sound cannot change once made, so
     *  the first one ("calls", which had none and made one short sound) is
     *  replaced by a new one. */
    const val CHANNEL_RING = "calls-ring"
    private const val CHANNEL_RING_OLD = "calls"
    private const val CHANNEL_ONGOING = "ongoing"
    private const val RING_ID = 41
    const val ONGOING_ID = 42
    const val SHARING_ID = 43

    /** What Telecom carries about a call to the connection service. */
    const val EXTRA_ROOM = "talk.call.room"
    const val EXTRA_CALL = "talk.call.id"
    const val EXTRA_VIDEO = "talk.call.video"
    const val EXTRA_NAME = "talk.call.name"

    /** Which of this process's calls an outgoing connection is for
     *  ([OnCall]): one ended before the system made its connection gets none. */
    const val EXTRA_SERIAL = "talk.call.serial"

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

    /** Where the call's sound goes, as the system says; null before it did. */
    private val routes = MutableStateFlow<CallAudio?>(null)

    /** The latest calls that rang here or were refused: a late or second
     *  word of one (the push after the live stream's) never rings again. */
    private val heard = object : LinkedHashSet<Long>() {
        override fun add(element: Long): Boolean = super.add(element).also { if (size > 50) remove(first()) }
    }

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
        // Also a call whose ring the system has not made yet: it gets none.
        synchronized(heard) { heard.add(callId) }
        waiting?.takeIf { it.callId == callId }?.let {
            waiting = null
            if (!answered) MissedCalls.show(context, it.roomId, it.callerName, it.video)
        }
        val ringsHere = ringing()?.callId == callId
        if (!ringsHere) return
        rings(context).done()
        disconnectRinging(context, callId, if (answered) DisconnectCause.ANSWERED_ELSEWHERE else DisconnectCause.MISSED)
    }

    /** The call ringing here now. */
    fun ringing(): TalkConnection? = current.value?.takeIf { it.state == Connection.STATE_RINGING }

    /** The ringing call [callId] goes: its notification and the system's
     *  call. Nobody took it: a missed call stays in the notifications. */
    private fun disconnectRinging(context: Context, callId: Long, cause: Int) {
        stopRinging(context)
        current.value?.takeIf { it.callId == callId && it.state == Connection.STATE_RINGING }?.let {
            it.setDisconnected(DisconnectCause(cause))
            it.destroy()
            if (cause == DisconnectCause.MISSED) MissedCalls.show(context, it.roomId, it.name, it.video)
        }
    }

    /** A call is placed while another chat's rings: that one is missed. */
    internal fun passOver(context: Context) {
        ringing()?.let { disconnectRinging(context, it.callId, DisconnectCause.MISSED) }
    }

    /** Another account's calls have ids of their own. */
    internal fun signedOut(context: Context) {
        ended(context)
        synchronized(heard) { heard.clear() }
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

    /** Tells the system a call is starting from here ([serial]: which of
     *  this process's calls, [OnCall]). */
    fun outgoing(context: Context, roomId: Long, name: String, video: Boolean, serial: Long) {
        val telecom = context.getSystemService(TelecomManager::class.java) ?: return
        val extras = Bundle().apply {
            putParcelable(TelecomManager.EXTRA_PHONE_ACCOUNT_HANDLE, handle(context))
            putBundle(TelecomManager.EXTRA_OUTGOING_CALL_EXTRAS, Bundle().apply {
                putString(EXTRA_NAME, name); putBoolean(EXTRA_VIDEO, video); putLong(EXTRA_SERIAL, serial)
            })
            if (video) putInt(TelecomManager.EXTRA_START_CALL_WITH_VIDEO_STATE, android.telecom.VideoProfile.STATE_BIDIRECTIONAL)
        }
        if (!may(context, android.Manifest.permission.MANAGE_OWN_CALLS)) return
        try {
            telecom.placeCall(Uri.fromParts(SCHEME, roomId.toString(), null), extras)
        } catch (e: SecurityException) {
            Log.w(TAG, "placeCall", e)
        }
    }

    /** Tells the system a call is ringing (the core's call_incoming, or
     *  Hearth's push: whichever is first, the other is the same call). */
    fun incoming(context: Context, invite: CallInvite) {
        synchronized(heard) { if (!heard.add(invite.callId)) return }
        // A chat has one call at a time: another from the one ringing here
        // means that one is over, its own word still on the way.
        ringing()?.takeIf { it.roomId == invite.roomId }?.let { disconnectRinging(context, it.callId, DisconnectCause.MISSED) }
        val room = current.value?.roomId ?: OnCall.room ?: waiting?.takeIf { SystemClock.elapsedRealtime() - waitingSince < MADE_WITHIN_MS }?.roomId
        if (room != null) {
            // One call at a time: never over one this device is dialing or
            // in. Anyone else is told of as a missed call, never dropped
            // without a word. That chat's own is the call it is in, or the
            // next one, told before the last one's end: heard again, it rings.
            if (room == invite.roomId) synchronized(heard) { heard.remove(invite.callId) }
            else MissedCalls.show(context, invite.roomId, invite.callerName, invite.video)
            return
        }
        give(context, invite)
    }

    /** Gives [invite] to the system, which makes its connection or refuses it. */
    private fun give(context: Context, invite: CallInvite) {
        val telecom = context.getSystemService(TelecomManager::class.java) ?: return
        val extras = Bundle().apply {
            putParcelable(TelecomManager.EXTRA_PHONE_ACCOUNT_HANDLE, handle(context))
            putBundle(TelecomManager.EXTRA_INCOMING_CALL_EXTRAS, Bundle().apply {
                putLong(EXTRA_ROOM, invite.roomId); putLong(EXTRA_CALL, invite.callId)
                putString(EXTRA_NAME, invite.callerName); putBoolean(EXTRA_VIDEO, invite.video)
            })
        }
        if (!may(context, android.Manifest.permission.MANAGE_OWN_CALLS)) return
        // A push can start the process with no screen, which registered the
        // account before; registering again changes nothing.
        register(context)
        waiting = invite
        waitingSince = SystemClock.elapsedRealtime()
        try {
            telecom.addNewIncomingCall(handle(context), extras)
        } catch (e: SecurityException) {
            Log.w(TAG, "addNewIncomingCall", e)
        }
    }

    /** The invite given to the system, whose connection is not made yet: a
     *  stop heard meanwhile clears it, and the connection is refused. */
    private var waiting: CallInvite? = null
    private var waitingSince = 0L

    /** The call the system refused once already ([refused]). */
    private var triedAgain = 0L

    /**
     * The system refused to ring [callId]. It hears of a ring's end and of
     * the next call on two ways, and the next call can be there first (30 ms
     * in a run of 2027-01-01: someone who hung up and called again at once):
     * it then counts two ringing calls and refuses the new one. So it is
     * given once more a moment later; refused again, or with another call
     * here by then, it is a missed call.
     */
    internal fun refused(context: Context, callId: Long) {
        val invite = waiting?.takeIf { it.callId == callId } ?: return
        val missed = {
            waiting = null
            MissedCalls.show(context, invite.roomId, invite.callerName, invite.video)
        }
        if (triedAgain == callId) return missed()
        triedAgain = callId
        android.os.Handler(android.os.Looper.getMainLooper()).postDelayed({
            // Stopped meanwhile: ringStopped has said what there is to say.
            if (waiting !== invite) return@postDelayed
            if (current.value != null || OnCall.room != null) missed() else give(context, invite)
        }, TRY_AGAIN_MS)
    }

    private const val TRY_AGAIN_MS = 500L

    /** The system makes [callId]'s connection now; false when its ring was
     *  stopped in the meantime. */
    internal fun takeWaiting(callId: Long): Boolean = (waiting?.callId == callId).also { waiting = null }

    /** The system makes a connection within this, or not at all. */
    private const val MADE_WITHIN_MS = 10_000L

    /**
     * Answer on the ringing call's notification, as the activity's intent
     * brought it: taken only when [token] is the token of the call ringing
     * now. The call's room, id and video come from that call. Anything
     * else (another app's intent, an intent read again after the call was
     * answered or ended) does nothing. True when the call was answered.
     */
    fun answer(context: Context, token: String?): Boolean {
        val c = ringing() ?: return false
        if (!AnswerToken.matches(token, c.answerToken)) return false
        answer(context, c)
        return true
    }

    /** [c] is answered, wherever that was pressed (the notification, the
     *  ringing screen, a headset, a watch, the car). The system hears it at
     *  once: a call left ringing would be stopped by Hearth's own word that
     *  it was answered. */
    internal fun answer(context: Context, c: TalkConnection) {
        if (c.state != Connection.STATE_RINGING) return
        stopRinging(context)
        c.setActive()
        OnCall.answer(context, c.roomId, c.callId, c.name, c.video)
    }

    /** The call reached the other side: the system marks it active. */
    fun connected() {
        current.value?.takeIf { it.state == Connection.STATE_DIALING }?.setActive()
    }

    /** Hang up, from anywhere outside the call's screen (the notification, a
     *  headset, Talk swiped away): the call here ends; with none, whatever
     *  the system still holds goes. Nothing is kept for a later call. */
    fun hangUp(context: Context) {
        if (!OnCall.hangUp()) ended(context)
    }

    /** The call is over: the system lets go at once, whatever the screen
     *  still says, so the next call can ring. */
    fun ended(context: Context) {
        stopRinging(context)
        current.value?.let {
            it.setDisconnected(DisconnectCause(DisconnectCause.LOCAL))
            it.destroy()
        }
        current.value = null
        routes.value = null
        wantsSpeaker = false
        CallService.finish()
    }

    /** Hearth has heard that the call is over: the service may go. */
    fun told() = CallService.finish()

    /** The call's foreground service, from the call's first moment (it needs
     *  the app in front, or a notification's or a push's grace) to its end. */
    fun hold(context: Context) {
        val intent = Intent(context, CallService::class.java)
        try {
            context.startService(intent)
        } catch (e: IllegalStateException) {
            // Behind other apps only a foreground service may start, and
            // only where the system lets it.
            try {
                context.startForegroundService(intent)
            } catch (e: IllegalStateException) {
                Log.w(TAG, "the call's service could not start", e)
            }
        }
    }

    /** The microphone or the camera came into use, or the app came in front:
     *  the service says what it holds now. */
    fun refresh() = CallService.refresh()

    /** The call on hold (an ordinary phone call was taken) goes on. */
    fun resume() {
        current.value?.takeIf { it.state == Connection.STATE_HOLDING }?.onUnhold()
    }

    private var wantsSpeaker = false

    /** The system's audio routes as the call's model uses them. */
    val audio = object : CallAudioSwitch {
        override val now: StateFlow<CallAudio?> = routes.asStateFlow()

        @Suppress("DEPRECATION")
        override fun select(route: CallRoute) {
            wantsSpeaker = false
            current.value?.setAudioRoute(route.system)
        }

        override fun preferSpeaker() {
            wantsSpeaker = true
            settleSpeaker()
        }
    }

    /** A video call starts on the speaker, unless a headset or the car has
     *  the sound: asked once, when the system first says where it goes. */
    @Suppress("DEPRECATION")
    private fun settleSpeaker() {
        val now = routes.value ?: return
        if (!wantsSpeaker) return
        wantsSpeaker = false
        if (now.route == CallRoute.Earpiece) current.value?.setAudioRoute(CallRoute.Speaker.system)
    }

    internal fun routed(c: TalkConnection, audio: CallAudio) {
        if (current.value !== c) return
        routes.value = audio
        settleSpeaker()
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
        // Opening shows the ringing call, with its chat behind it; Answer
        // carries the call's token instead, which only this process knows
        // (Calls.answer).
        val open = { answer: Boolean, code: Int ->
            val intent = Intent(context, TalkActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
                .putExtra(ChatNotifications.EXTRA_ROOM, c.roomId)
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
            .setContentIntent(open(false, 6))
            .setFullScreenIntent(open(false, 1), true)
            .setStyle(NotificationCompat.CallStyle.forIncomingCall(person, decline, open(true, 2)).setIsVideo(c.video))
            .build()
        // The ringtone and the vibration again and again until it is taken
        // away: a phone rings, it does not chime once.
        n.flags = n.flags or Notification.FLAG_INSISTENT
        // Posted also when the person refused notifications: Android lets
        // an app with calls of its own show a call's notification all the
        // same (the POST_NOTIFICATIONS exemption for self-managed calls).
        channels(context)
        context.getSystemService(NotificationManager::class.java)?.notify(RING_ID, n)
    }

    /** Whether a ring's notification can show at all: not where the person
     *  turned Talk's notifications, or its calls, off in the settings (from
     *  Android 13 calls show all the same). In front, Talk shows the ringing
     *  call itself whatever this says: do not disturb hides the notification. */
    fun ringsVisibly(context: Context): Boolean {
        val nm = context.getSystemService(NotificationManager::class.java) ?: return false
        if (nm.getNotificationChannel(CHANNEL_RING)?.importance == NotificationManager.IMPORTANCE_NONE) return false
        return Build.VERSION.SDK_INT >= 33 || nm.areNotificationsEnabled()
    }

    /** Whether a call may take the whole screen of a locked phone (Android
     *  14 lets the person, or the store, take that away). */
    fun ringsFullScreen(context: Context): Boolean =
        Build.VERSION.SDK_INT < 34 || context.getSystemService(NotificationManager::class.java)?.canUseFullScreenIntent() == true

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
            context, 4, Intent(context, TalkActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE,
        )
        val hangUp = PendingIntent.getService(
            context, 5, Intent(context, CallService::class.java).setAction(CallService.HANG_UP), PendingIntent.FLAG_IMMUTABLE,
        )
        val person = androidx.core.app.Person.Builder().setName((c?.name ?: OnCall.name)?.ifEmpty { null } ?: context.getString(R.string.app_name)).build()
        return NotificationCompat.Builder(context, CHANNEL_ONGOING)
            .setSmallIcon(R.drawable.ic_call)
            .setContentTitle(context.getString(R.string.ongoing_call))
            .setContentIntent(open)
            .setOngoing(true)
            .setCategory(NotificationCompat.CATEGORY_CALL)
            .setStyle(NotificationCompat.CallStyle.forOngoingCall(person, hangUp))
            .build()
    }

    /** What stands in the notifications while this phone's screen is shared,
     *  over any app, with Stop sharing (LiveKit's capture service shows it). */
    internal fun sharing(context: Context): Notification {
        val open = PendingIntent.getActivity(
            context, 9, Intent(context, TalkActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE,
        )
        val stop = PendingIntent.getService(
            context, 10, Intent(context, CallService::class.java).setAction(CallService.STOP_SHARING), PendingIntent.FLAG_IMMUTABLE,
        )
        return NotificationCompat.Builder(context, ongoingChannel(context))
            .setSmallIcon(R.drawable.ic_share_screen)
            // While the screen is shared Android 15 hides what private
            // notifications say, and it folds an app's silent ones together:
            // this one stays by itself and readable, with its Stop.
            .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
            .setGroup("sharing")
            .setContentTitle(context.getString(R.string.sharing_screen))
            .setContentText(OnCall.name)
            .setContentIntent(open)
            .setOngoing(true)
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
            .addAction(0, context.getString(R.string.stop_sharing), stop)
            .build()
    }

    /** The channel of whatever is going on (a call, a meeting), made. */
    internal fun ongoingChannel(context: Context): String {
        channels(context)
        return CHANNEL_ONGOING
    }

    private fun channels(context: Context) {
        val nm = context.getSystemService(NotificationManager::class.java) ?: return
        if (nm.getNotificationChannel(CHANNEL_RING) == null) {
            // Calls the person had turned off stay off.
            val off = nm.getNotificationChannel(CHANNEL_RING_OLD)?.importance == NotificationManager.IMPORTANCE_NONE
            nm.createNotificationChannel(
                NotificationChannel(
                    CHANNEL_RING, context.getString(R.string.calls_channel),
                    if (off) NotificationManager.IMPORTANCE_NONE else NotificationManager.IMPORTANCE_HIGH,
                ).apply {
                    // The phone's own ringtone, as a ringtone: silent mode and
                    // do not disturb treat it as they treat any call.
                    setSound(
                        RingtoneManager.getDefaultUri(RingtoneManager.TYPE_RINGTONE),
                        AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_NOTIFICATION_RINGTONE)
                            .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION).build(),
                    )
                    enableVibration(true)
                    vibrationPattern = longArrayOf(0, 1_000, 1_000)
                },
            )
        }
        nm.deleteNotificationChannel(CHANNEL_RING_OLD)
        nm.createNotificationChannel(NotificationChannel(CHANNEL_ONGOING, context.getString(R.string.ongoing_call), NotificationManager.IMPORTANCE_LOW))
    }

    /** Whether the app holds [permission] (MANAGE_OWN_CALLS is granted at
     *  install; notifications are the person's choice). */
    internal fun may(context: Context, permission: String) =
        androidx.core.content.ContextCompat.checkSelfPermission(context, permission) == PackageManager.PERMISSION_GRANTED

    /** The URI scheme of Talk's calls in the system's call log ("talk:<room>"). */
    private const val SCHEME = "talk"
}

/** A route as android.telecom names it. */
@Suppress("DEPRECATION")
private val CallRoute.system: Int
    get() = when (this) {
        CallRoute.Earpiece -> CallAudioState.ROUTE_EARPIECE
        CallRoute.Speaker -> CallAudioState.ROUTE_SPEAKER
        CallRoute.Bluetooth -> CallAudioState.ROUTE_BLUETOOTH
        CallRoute.Headset -> CallAudioState.ROUTE_WIRED_HEADSET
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
        // An ordinary phone call taken meanwhile puts this one on hold (the
        // system ends a call that cannot be held).
        connectionCapabilities = CAPABILITY_HOLD or CAPABILITY_SUPPORT_HOLD or CAPABILITY_MUTE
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

    override fun onAnswer() = Calls.answer(context, this)

    override fun onAnswer(videoState: Int) = onAnswer()

    override fun onReject() {
        if (state != STATE_RINGING) return
        Calls.stopRinging(context)
        // Hearth is told here, whether or not Talk is open.
        CallService.decline(context, roomId, callId)
        setDisconnected(DisconnectCause(DisconnectCause.REJECTED))
        destroy()
    }

    override fun onDisconnect() = Calls.hangUp(context)

    override fun onAbort() = onDisconnect()

    override fun onHold() {
        setOnHold()
        OnCall.held(true)
    }

    override fun onUnhold() {
        setActive()
        OnCall.held(false)
    }

    @Deprecated("The call endpoints that replace it are Android 14's; this one works on all.")
    @Suppress("DEPRECATION")
    override fun onCallAudioStateChanged(state: CallAudioState) {
        val routes = CallRoute.entries.filter { state.supportedRouteMask and it.system != 0 }
        val route = CallRoute.entries.firstOrNull { it.system == state.route } ?: return
        // The headset's own name needs the nearby devices permission, which
        // Talk does not ask for: without it, "Bluetooth".
        val name = try {
            (state.activeBluetoothDevice ?: state.supportedBluetoothDevices.firstOrNull())?.let { if (Build.VERSION.SDK_INT >= 30) it.alias else it.name }
        } catch (e: SecurityException) {
            null
        }
        Calls.routed(this, CallAudio(route, routes, name))
    }
}

/** The system's door to Talk's calls (TelecomManager binds it). */
class TalkConnectionService : ConnectionService() {
    override fun onCreateOutgoingConnection(account: PhoneAccountHandle?, request: ConnectionRequest): Connection {
        val extras = request.extras ?: Bundle.EMPTY
        val room = request.address?.schemeSpecificPart?.toLongOrNull() ?: 0
        // Ended before the system got this far: no connection is left behind.
        if (extras.getLong(Calls.EXTRA_SERIAL) != OnCall.serial) return Connection.createCanceledConnection()
        return TalkConnection(applicationContext, room, 0, extras.getString(Calls.EXTRA_NAME).orEmpty(), extras.getBoolean(Calls.EXTRA_VIDEO))
            .also { it.setDialing(); Calls.created(it) }
    }

    override fun onCreateIncomingConnection(account: PhoneAccountHandle?, request: ConnectionRequest): Connection {
        val x = request.extras?.getBundle(TelecomManager.EXTRA_INCOMING_CALL_EXTRAS) ?: request.extras ?: Bundle.EMPTY
        // The ring stopped before the system got this far.
        if (!Calls.takeWaiting(x.getLong(Calls.EXTRA_CALL))) return Connection.createCanceledConnection()
        return TalkConnection(applicationContext, x.getLong(Calls.EXTRA_ROOM), x.getLong(Calls.EXTRA_CALL), x.getString(Calls.EXTRA_NAME).orEmpty(), x.getBoolean(Calls.EXTRA_VIDEO))
            .also { it.setRinging(); Calls.created(it); Calls.ringing(applicationContext, it.callId) }
    }

    override fun onCreateOutgoingConnectionFailed(account: PhoneAccountHandle?, request: ConnectionRequest?) {
        Log.w("talk.calls", "the system refused the outgoing call")
    }

    override fun onCreateIncomingConnectionFailed(account: PhoneAccountHandle?, request: ConnectionRequest?) {
        Log.w("talk.calls", "the system refused the incoming call")
        val x = request?.extras?.getBundle(TelecomManager.EXTRA_INCOMING_CALL_EXTRAS) ?: request?.extras ?: return
        Calls.refused(applicationContext, x.getLong(Calls.EXTRA_CALL))
    }
}

/**
 * The call's foreground service, from dialing or answering to the end: a
 * phone call that uses the microphone and, while it is on, the camera. The
 * last two are types of their own: without them Android cuts the
 * microphone and the camera off once Talk is behind other apps. They need
 * the person's permission and the app in front when they are named, so
 * they are named again as each comes into use ([Calls.refresh]).
 *
 * Its actions come from the notifications. Talk swiped away from Recents
 * hangs up: the screen is gone and nobody could end the call in it.
 */
class CallService : Service() {
    override fun onCreate() {
        running = this
    }

    override fun onDestroy() {
        if (running === this) running = null
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            HANG_UP -> Calls.hangUp(this)
            STOP_SHARING -> OnCall.stopSharing()
            DECLINE -> Calls.ringing()?.onReject()
            TELL_DECLINED -> OnCall.decline(this, intent.getLongExtra(Calls.EXTRA_ROOM, 0), intent.getLongExtra(Calls.EXTRA_CALL, 0), ::rest)
            else -> show()
        }
        if (intent?.action != TELL_DECLINED) rest()
        return START_NOT_STICKY
    }

    /** Stops once nothing is left to do: no call, and no hang-up or decline
     *  still on its way to Hearth. */
    private fun rest() {
        if (OnCall.room == null && !OnCall.telling) {
            ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
            stopSelf()
        }
    }

    /** In the foreground as what the call uses now. */
    private fun show() {
        val phone = ServiceInfo.FOREGROUND_SERVICE_TYPE_PHONE_CALL
        val uses = if (Build.VERSION.SDK_INT < 30) 0 else {
            var t = phone
            if (Calls.may(this, android.Manifest.permission.RECORD_AUDIO)) t = t or ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE
            if (OnCall.camera && Calls.may(this, android.Manifest.permission.CAMERA)) t = t or ServiceInfo.FOREGROUND_SERVICE_TYPE_CAMERA
            t
        }
        // Answered behind other apps (a headset), the microphone may not be
        // named yet: a phone call then, and again when Talk comes in front.
        for (type in listOf(uses, if (Build.VERSION.SDK_INT < 30) 0 else phone).distinct()) {
            try {
                ServiceCompat.startForeground(this, Calls.ONGOING_ID, Calls.ongoing(this), type)
                return
            } catch (e: SecurityException) {
                Log.w("talk.calls", "the call's service without type $type", e)
            } catch (e: IllegalStateException) {
                Log.w("talk.calls", "the call's service stays behind", e)
                return
            }
        }
    }

    override fun onTaskRemoved(rootIntent: Intent?) {
        Calls.hangUp(this)
    }

    override fun onBind(intent: Intent?): IBinder? = null

    companion object {
        const val HANG_UP = "talk.call.hangup"
        const val STOP_SHARING = "talk.call.stopSharing"
        const val DECLINE = "talk.call.decline"
        private const val TELL_DECLINED = "talk.call.declined"

        private var running: CallService? = null

        internal fun refresh() {
            running?.takeIf { OnCall.room != null }?.show()
        }

        internal fun finish() {
            running?.rest()
        }

        /** Tells Hearth of a declined call from the service, which keeps the
         *  process until Hearth answered: Talk may well not be open. */
        internal fun decline(context: Context, roomId: Long, callId: Long) {
            running?.let { service ->
                OnCall.decline(service, roomId, callId) { service.rest() }
                return
            }
            val told = Intent(context, CallService::class.java).setAction(TELL_DECLINED).putExtra(Calls.EXTRA_ROOM, roomId).putExtra(Calls.EXTRA_CALL, callId)
            try {
                context.startService(told)
            } catch (e: IllegalStateException) {
                OnCall.decline(context, roomId, callId) {}
            }
        }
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
        // Firebase calls from its own thread; calls are the main thread's.
        kotlinx.coroutines.runBlocking(kotlinx.coroutines.Dispatchers.Main.immediate) { act(context, p) }
        return true
    }

    private fun act(context: Context, p: com.danvics.hearth.core.CallPush) {
        when (p.state) {
            com.danvics.hearth.core.CallPushState.RING ->
                Calls.incoming(context, CallInvite(p.callId, p.roomId, 0, p.callerName, p.video))
            com.danvics.hearth.core.CallPushState.ANSWERED, com.danvics.hearth.core.CallPushState.END ->
                Calls.ringStopped(context, p.callId, answered = p.state == com.danvics.hearth.core.CallPushState.ANSWERED)
        }
    }
}
