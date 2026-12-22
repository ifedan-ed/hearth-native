package com.danvics.hearth.push

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import com.danvics.hearth.R
import com.danvics.hearth.app.HearthApplication
import com.danvics.hearth.app.MainActivity
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.ShownNotification
import com.danvics.hearth.transfers.Work
import kotlinx.coroutines.flow.MutableStateFlow

/**
 * Hearth's notifications on the phone. Hearth pushes each one through
 * FCM with its data (id, kind, link), and [PushService] has it shown here,
 * the app in front, behind or closed. A tap starts the app with the data
 * ([LINK]), and MainActivity opens the link. Each is shown under Hearth's
 * id ([tag]), so one read or deleted anywhere is taken off the shade again
 * ([follow]); one tapped or swiped away here, alone or with Clear all, is
 * read in Hearth ([read]).
 */
object Notifications {
    /** The channel's id, as the manifest's Firebase default names it. */
    const val CHANNEL = "notifications"

    /** The intent extra (and the push's data key) of what a tap opens:
     *  a path on Hearth, such as /files/all/Documents. */
    const val LINK = "link"

    /** The intent extra (and the push's data key) of Hearth's id. */
    const val ID = "id"

    /** The FCM token as it changes, for the signed-in app to give Hearth. */
    val tokens = MutableStateFlow<String?>(null)

    /** The channel, made when the app starts so a push that Android shows
     *  by itself finds it. */
    fun channel(context: Context) {
        context.getSystemService(NotificationManager::class.java).createNotificationChannel(
            NotificationChannel(CHANNEL, context.getString(R.string.notifications), NotificationManager.IMPORTANCE_DEFAULT),
        )
    }

    /** The data's kind of Hearth's silent push: notifications were read
     *  or removed somewhere, with the unread count left ("badge"). */
    const val BADGE = "badge"

    /** The unread count a push carries ({kind: "badge", badge: N}, as
     *  Hearth's internal/push sends it); null for any other push. The
     *  app read "count" before, which Hearth never sent, so a count push
     *  did nothing (found 2026-12-10). */
    fun badgeCount(data: Map<String, String>): Int? =
        if (data["kind"] == BADGE) data["badge"]?.toIntOrNull()?.coerceAtLeast(0) else null

    /** The tag one of Hearth's notifications is shown under: "n" and
     *  Hearth's id. Hearth's push names it for the ones Android shows by
     *  itself (the app behind), and [show] uses the same in front, so
     *  each can be found again and taken off the shade. */
    fun tag(id: Long): String = "n$id"

    /** Hearth's id of a shown notification by its tag; null for one
     *  shown without (a build or a Hearth from before the tags, the test
     *  notification). */
    fun idOf(tag: String?): Long? = tag?.takeIf { it.startsWith("n") }?.drop(1)?.toLongOrNull()

    /**
     * The shade follows the bell: of Hearth's notifications Android
     * shows, those the core says are read or gone (bellWithdrawn: read
     * here or elsewhere, deleted, cleared) are taken off, and the
     * launcher's dot or number with them (Android counts it from what is
     * shown). One shown without Hearth's id cannot be told apart, so
     * those go only when nothing is left unread. Called after every
     * change of the bell on the device, and after Hearth's silent push.
     */
    fun follow(context: Context, core: HearthInterface) {
        val manager = context.getSystemService(NotificationManager::class.java)
        val ours = manager.activeNotifications.filter { it.notification.channelId == CHANNEL }
        if (ours.isEmpty()) return
        try {
            val gone = core.bellWithdrawn(ours.mapNotNull { n -> idOf(n.tag)?.let { ShownNotification(it, n.postTime) } }).toSet()
            val noneUnread = core.bell().unread == 0u
            ours.filter { n -> idOf(n.tag)?.let { it in gone } ?: noneUnread }.forEach { manager.cancel(it.tag, it.id) }
        } catch (e: CoreException) {
            // Signed out: the session's end clears what is shown.
        }
    }

    /** Hearth's unread count alone (its silent push, when Hearth could
     *  not be reached to read the list): none left takes Hearth's
     *  notifications off the shade. With some left, those shown stay
     *  until the list is read. */
    fun badge(context: Context, unread: Int) {
        if (unread > 0) return
        val manager = context.getSystemService(NotificationManager::class.java)
        manager.activeNotifications.filter { it.notification.channelId == CHANNEL }.forEach { manager.cancel(it.tag, it.id) }
    }

    /** One tapped or swiped off the shade: read in Hearth, not deleted, so
     *  it can still be found. The core queues it, and the work sends it,
     *  once there is a network and with the app closed too. Off the main
     *  thread: a closed app opens its core for it. */
    fun read(context: Context, id: Long) {
        val hearth = (context.applicationContext as HearthApplication).current()?.takeIf { it.signedIn() }?.hearth ?: return
        try {
            hearth.bellMarkRead(id)
            Work.bell(context)
        } catch (e: CoreException) {
            // Signed out meanwhile: nothing is Hearth's to know.
        }
    }

    /** Shows one notification; a tap opens [link] in the app. [id] is
     *  Hearth's (shown under its [tag], so it shows once and can be
     *  withdrawn), or null for a push that is none of the bell's, which
     *  takes a place of its own by [fallback]. Nothing when the person
     *  has turned the app's notifications off. */
    fun show(context: Context, id: Long?, fallback: Int, title: String, body: String, link: String) {
        val open = Intent(context, MainActivity::class.java).putExtra(LINK, link).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        // Android sends this for a swipe and for Clear all, never when the
        // app takes the notification away itself.
        val dismissed = id?.let {
            open.putExtra(ID, it.toString())
            PendingIntent.getBroadcast(context, it.toInt(), Intent(context, DismissedReceiver::class.java).putExtra(ID, it), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        }
        val tap = PendingIntent.getActivity(context, id?.toInt() ?: fallback, open, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        val n = NotificationCompat.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_notifications)
            .setContentTitle(title)
            .setContentText(body)
            .setStyle(NotificationCompat.BigTextStyle().bigText(body))
            .setAutoCancel(true)
            .setContentIntent(tap)
            .setDeleteIntent(dismissed)
            .build()
        try {
            // Under the tag alone (id 0), as Android shows Hearth's own
            // when the app is behind.
            if (id != null) NotificationManagerCompat.from(context).notify(tag(id), 0, n) else NotificationManagerCompat.from(context).notify(fallback, n)
        } catch (e: SecurityException) {
            // Notifications are off for the app: nothing to show.
        }
    }
}
