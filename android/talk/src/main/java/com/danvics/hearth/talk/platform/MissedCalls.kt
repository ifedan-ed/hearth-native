package com.danvics.hearth.talk.platform

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import androidx.core.app.NotificationCompat
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.app.TalkActivity

/**
 * Calls that rang here and nobody took, and calls that came while this
 * phone was in another: one notification a chat, the caller's name and the
 * kind of call. A tap opens the chat; opening the chat takes it away.
 */
object MissedCalls {
    const val CHANNEL = "missed"

    /** Every chat's has this id under its own tag. */
    private const val ID = 7200

    private fun tag(room: Long) = "missed-$room"

    fun show(context: Context, room: Long, name: String, video: Boolean) {
        val nm = context.getSystemService(NotificationManager::class.java) ?: return
        nm.createNotificationChannel(NotificationChannel(CHANNEL, context.getString(R.string.missed_channel), NotificationManager.IMPORTANCE_DEFAULT))
        val tap = PendingIntent.getActivity(
            context, tag(room).hashCode(),
            Intent(context, TalkActivity::class.java).putExtra(ChatNotifications.EXTRA_ROOM, room)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val n = NotificationCompat.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_call_missed)
            .setContentTitle(name)
            .setContentText(context.getString(if (video) R.string.missed_video_call else R.string.missed_call))
            .setCategory(NotificationCompat.CATEGORY_MISSED_CALL)
            .setContentIntent(tap)
            .setAutoCancel(true)
            .build()
        nm.notify(tag(room), ID, n)
    }

    /** The chat was opened. */
    fun clear(context: Context, room: Long) {
        context.getSystemService(NotificationManager::class.java)?.cancel(tag(room), ID)
    }
}
