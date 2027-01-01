package com.danvics.hearth.talk.platform

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import androidx.core.app.NotificationCompat
import com.danvics.hearth.core.ChatPush
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.app.TalkActivity
import kotlinx.coroutines.flow.MutableStateFlow

/**
 * Talk's notifications of new messages (Hearth's internal/push chat.go):
 * one per chat, brought up to date by each push ("3 new messages"), the
 * chat's name or who wrote over it, never the words (Talk's messages are
 * sealed; the push carries none). A tap opens the chat. A chat on the
 * screen gets none; a chat read anywhere (Hearth's chat-read push, the
 * chat opened here, its unread gone from the list) loses its own.
 *
 * Hearth sends them as data messages on Talk's one FCM token (the one
 * calls ring through), so the app draws them itself, also when it was
 * closed: Firebase starts TalkPushService for each. The channel is an
 * ordinary one: the phone's do not disturb silences it as any message.
 */
object ChatNotifications {
    /** The channel of new messages. */
    const val CHANNEL = "messages"

    /** The extra of a notification's tap: the chat to open. Any app could
     *  send it; it opens a chat of the person's own and nothing more. */
    const val EXTRA_ROOM = "talk.open.room"

    /** Every chat's notification has this id under its own tag (talk-<room>). */
    private const val ID = 7100

    /** The chat a notification's tap asked for, for the shell to open. */
    val opened = MutableStateFlow<Long?>(null)

    /** The chat on the screen while the app is in front, or null: it gets
     *  no notification (its messages show as they come). */
    @Volatile var onScreen: Long? = null

    private fun tag(room: Long) = "talk-$room"

    /** A push's data as JSON; false when it is no chat push. */
    fun received(context: Context, payload: String): Boolean {
        val p = com.danvics.hearth.core.chatPush(payload) ?: return false
        if (p.read) clear(context, p.roomId) else show(context, p)
        return true
    }

    /** Shows (or brings up to date) a chat's notification. */
    @Synchronized
    fun show(context: Context, p: ChatPush) {
        if (onScreen == p.roomId) return
        val nm = context.getSystemService(NotificationManager::class.java) ?: return
        if (!nm.areNotificationsEnabled()) return
        channel(context, nm)
        val tap = PendingIntent.getActivity(
            context, p.roomId.hashCode(),
            Intent(context, TalkActivity::class.java).putExtra(EXTRA_ROOM, p.roomId)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val n = NotificationCompat.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_chat)
            .setContentTitle(p.title)
            .setContentText(p.body)
            .setCategory(NotificationCompat.CATEGORY_MESSAGE)
            .setContentIntent(tap)
            .setAutoCancel(true)
            .build()
        nm.notify(tag(p.roomId), ID, n)
    }

    /** Takes a chat's notification away (read here or elsewhere). */
    fun clear(context: Context, room: Long) {
        context.getSystemService(NotificationManager::class.java)?.cancel(tag(room), ID)
    }

    /** A later push may already have replaced this room's notification.
     *  Check the current post under the same lock as show(). */
    @Synchronized
    fun clearRead(context: Context, rooms: Set<Long>, beforeMs: Long) {
        val nm = context.getSystemService(NotificationManager::class.java) ?: return
        for (notice in nm.activeNotifications) {
            val room = roomOf(notice) ?: continue
            if (room in rooms && notice.postTime < beforeMs) nm.cancel(notice.tag, ID)
        }
    }

    /** The chats whose notification shows now. */
    fun shown(context: Context): Set<Long> =
        context.getSystemService(NotificationManager::class.java)?.activeNotifications.orEmpty().mapNotNull(::roomOf).toSet()

    private fun roomOf(notice: android.service.notification.StatusBarNotification): Long? =
        if (notice.id == ID) notice.tag?.removePrefix("talk-")?.toLongOrNull() else null

    private fun channel(context: Context, nm: NotificationManager) {
        if (nm.getNotificationChannel(CHANNEL) != null) return
        nm.createNotificationChannel(NotificationChannel(CHANNEL, context.getString(R.string.messages_channel), NotificationManager.IMPORTANCE_HIGH))
    }

    /** A tap's intent: the chat it opens, read once. Hearth's app names
     *  the chat of a Talk link by its address (/talk/r/12). */
    fun fromIntent(intent: Intent) {
        val path = intent.data?.pathSegments.orEmpty()
        if (path.size >= 3 && path[0] == "talk" && path[1] == "r") {
            intent.data = null
            path[2].toLongOrNull()?.takeIf { it > 0 }?.let { opened.value = it }
        }
        val room = intent.getLongExtra(EXTRA_ROOM, 0L)
        if (room == 0L) return
        intent.removeExtra(EXTRA_ROOM)
        opened.value = room
    }
}
