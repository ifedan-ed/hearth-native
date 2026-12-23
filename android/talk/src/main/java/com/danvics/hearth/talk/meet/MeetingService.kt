package com.danvics.hearth.talk.meet

import android.Manifest
import android.app.Notification
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.Uri
import android.os.Build
import android.os.IBinder
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.Person
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.platform.Calls

/** What a meeting uses while the person is in it, or waits in its lobby. */
data class MeetingUse(val title: String, val microphone: Boolean, val camera: Boolean)

/** Keeps a meeting going behind other apps ([MeetingService]; tests give
 *  their own). */
fun interface MeetingHold {
    /** What the meeting uses now; null once it is over. */
    fun uses(use: MeetingUse?)
}

/**
 * A meeting's foreground service, from Join to its end: without one
 * Android silences the microphone, stops the camera and may freeze Talk
 * once another app is in front. As the call's service (CallService) it is
 * a phone call that uses the microphone and, while it is on, the camera;
 * those two are named again as each comes into use. It begins in the lobby,
 * with Talk in front: let in behind another app, the microphone could not
 * be named any more.
 *
 * Its notification opens the meeting again and hangs up. Talk swiped away
 * from Recents hangs up too. Main thread only, one meeting at a time.
 */
class MeetingService : Service() {
    /** Shown in the foreground once: Android ends an app whose service was
     *  asked there and stops without having been. */
    private var shown = false

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == HANG_UP) held?.hangUp?.invoke()
        show()
        return START_NOT_STICKY
    }

    /** In the foreground as what the meeting uses now, or stopped. */
    private fun show() {
        running = this
        val now = held
        val use = now?.use
        if (now == null || use == null) {
            // Over before the service came up.
            if (!shown) front(listOf(phoneCall), null, MeetingUse("", microphone = false, camera = false))
            ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
            stopSelf()
            return
        }
        var all = phoneCall
        if (Build.VERSION.SDK_INT >= 30) {
            if (use.microphone && Calls.may(this, Manifest.permission.RECORD_AUDIO)) all = all or ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE
            if (use.camera && Calls.may(this, Manifest.permission.CAMERA)) all = all or ServiceInfo.FOREGROUND_SERVICE_TYPE_CAMERA
        }
        front(listOf(all, phoneCall).distinct(), now.link, use)
    }

    private val phoneCall = if (Build.VERSION.SDK_INT < 30) 0 else ServiceInfo.FOREGROUND_SERVICE_TYPE_PHONE_CALL

    /** In the foreground as the first of [types] Android allows now. */
    private fun front(types: List<Int>, link: Uri?, use: MeetingUse) {
        for (type in types) {
            try {
                ServiceCompat.startForeground(this, ID, notification(link, use), type)
                shown = true
                return
            } catch (e: SecurityException) {
                Log.w(TAG, "the meeting's service without type $type", e)
            } catch (e: IllegalStateException) {
                Log.w(TAG, "the meeting's service stays behind", e)
                return
            }
        }
    }

    /** The meeting's name, a tap back into it, and Hang up. */
    private fun notification(link: Uri?, use: MeetingUse): Notification {
        // The meeting's own screen, on top of its task: told of the same
        // link again it stays as it is (MeetingActivity.onNewIntent).
        val open = PendingIntent.getActivity(
            this, 7,
            Intent(Intent.ACTION_VIEW, link, this, MeetingActivity::class.java)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val hangUp = PendingIntent.getService(this, 8, Intent(this, MeetingService::class.java).setAction(HANG_UP), PendingIntent.FLAG_IMMUTABLE)
        val name = use.title.ifBlank { getString(R.string.meeting) }
        return NotificationCompat.Builder(this, Calls.ongoingChannel(this))
            .setSmallIcon(R.drawable.ic_video)
            .setContentTitle(name)
            .setContentIntent(open)
            .setOngoing(true)
            .setCategory(NotificationCompat.CATEGORY_CALL)
            .setStyle(NotificationCompat.CallStyle.forOngoingCall(Person.Builder().setName(name).build(), hangUp))
            .build()
    }

    override fun onTaskRemoved(rootIntent: Intent?) {
        held?.hangUp?.invoke()
    }

    override fun onDestroy() {
        if (running === this) running = null
    }

    override fun onBind(intent: Intent?): IBinder? = null

    /** The meeting of one screen: what it uses, and how it is left. */
    class Hold(context: Context, internal val link: Uri) : MeetingHold {
        private val app = context.applicationContext
        internal var use: MeetingUse? = null
        internal var hangUp: () -> Unit = {}

        /** Says how the notification's Hang up leaves this meeting. */
        fun leaves(by: () -> Unit) {
            hangUp = by
        }

        override fun uses(use: MeetingUse?) {
            this.use = use
            if (use == null) {
                // Another meeting may have taken the service meanwhile.
                if (held !== this) return
                held = null
                running?.show()
                return
            }
            held = this
            running?.let { return it.show() }
            try {
                ContextCompat.startForegroundService(app, Intent(app, MeetingService::class.java))
            } catch (e: IllegalStateException) {
                Log.w(TAG, "a meeting's service cannot start behind other apps", e)
            }
        }
    }

    companion object {
        private const val TAG = "talk.meeting"
        const val HANG_UP = "talk.meeting.hangup"
        const val ID = 44

        /** The meeting going on, and the service while it runs. */
        private var held: Hold? = null
        private var running: MeetingService? = null
    }
}
