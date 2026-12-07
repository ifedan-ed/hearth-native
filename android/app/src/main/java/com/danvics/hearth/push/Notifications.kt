package com.danvics.hearth.push

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import com.danvics.hearth.R
import com.danvics.hearth.app.MainActivity
import kotlinx.coroutines.flow.MutableStateFlow

/**
 * Hearth's notifications on the phone. Hearth pushes each one through
 * FCM as a notification with its data (id, kind, link): with the app
 * closed or in the background Android shows it by itself, on [CHANNEL]
 * (the manifest names it as Firebase's default); with the app in front
 * the push comes to [PushService], which shows the same here. A tap
 * starts the app with the data ([LINK]), and MainActivity opens the link.
 */
object Notifications {
    /** The channel's id, as the manifest's Firebase default names it. */
    const val CHANNEL = "notifications"

    /** The intent extra (and the push's data key) of what a tap opens:
     *  a path on Hearth, such as /files/all/Documents. */
    const val LINK = "link"

    /** The FCM token as it changes, for the signed-in app to give Hearth. */
    val tokens = MutableStateFlow<String?>(null)

    /** The channel, made when the app starts so a push that Android shows
     *  by itself finds it. */
    fun channel(context: Context) {
        context.getSystemService(NotificationManager::class.java).createNotificationChannel(
            NotificationChannel(CHANNEL, context.getString(R.string.notifications), NotificationManager.IMPORTANCE_DEFAULT),
        )
    }

    /** The data's kind of Hearth's unread count (with "count"). */
    const val BADGE = "badge"

    /** The unread count a push carries ({kind: "badge", count: N}); null
     *  for any other push. */
    fun badgeCount(data: Map<String, String>): Int? =
        if (data["kind"] == BADGE) data["count"]?.toIntOrNull()?.coerceAtLeast(0) else null

    /** Hearth's unread count changed: none left takes Hearth's
     *  notifications off the shade, and with them the launcher's dot or
     *  number (counted from the notifications shown). With some left,
     *  those shown stay as they are. */
    fun badge(context: Context, unread: Int) {
        if (unread > 0) return
        val manager = context.getSystemService(NotificationManager::class.java)
        manager.activeNotifications.filter { it.notification.channelId == CHANNEL }.forEach { manager.cancel(it.tag, it.id) }
    }

    /** Shows one notification; a tap opens [link] in the app. Nothing
     *  when the person has turned the app's notifications off. */
    fun show(context: Context, id: Int, title: String, body: String, link: String) {
        val open = Intent(context, MainActivity::class.java).putExtra(LINK, link).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        val tap = PendingIntent.getActivity(context, id, open, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        val n = NotificationCompat.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_notifications)
            .setContentTitle(title)
            .setContentText(body)
            .setStyle(NotificationCompat.BigTextStyle().bigText(body))
            .setAutoCancel(true)
            .setContentIntent(tap)
            .build()
        try {
            NotificationManagerCompat.from(context).notify(id, n)
        } catch (e: SecurityException) {
            // Notifications are off for the app: nothing to show.
        }
    }
}
