package com.danvics.hearth.push

import android.content.Intent
import com.danvics.hearth.app.HearthApplication
import com.danvics.hearth.core.CoreException
import com.google.firebase.messaging.FirebaseMessagingService
import com.google.firebase.messaging.RemoteMessage
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeoutOrNull

/**
 * Firebase's door into the app: a new token (kept in [Notifications.tokens]
 * for the signed-in app to give Hearth, HearthRoot), a notification of
 * Hearth's, and Hearth's silent push when notifications were read or
 * removed somewhere (data only): the bell reads Hearth's list and what
 * the shade still shows of those is taken off.
 */
class PushService : FirebaseMessagingService() {
    override fun onNewToken(token: String) {
        Notifications.tokens.value = token
    }

    /**
     * With the app behind or closed, Firebase shows a push's notification
     * itself and never calls [onMessageReceived]; that one tells nobody
     * when it is swiped away. So its words are moved into the data and the
     * mark by which Firebase knows a notification is taken off: every push
     * then comes to [onMessageReceived], and the app shows it. (Hearth goes
     * on sending notifications, which apps from before this need.)
     */
    override fun handleIntent(intent: Intent) {
        intent.extras?.let { RemoteMessage(it).notification }?.let { n ->
            intent.putExtra(TITLE, n.title).putExtra(BODY, n.body)
            SHOWN_BY_FIREBASE.forEach(intent::removeExtra)
        }
        super.handleIntent(intent)
    }

    /**
     * Nobody signed in: a push still on its way when the session ended, or
     * of a session that ended with Hearth out of reach. It is for whoever
     * was signed in, and is not shown.
     */
    override fun onMessageReceived(message: RemoteMessage) {
        if (!(applicationContext as HearthApplication).hasKeptSession()) return
        Notifications.badgeCount(message.data)?.let { changedElsewhere(it); return }
        val title = message.data[TITLE] ?: return
        // Hearth's id of the notification keeps one from showing twice
        // and lets it be withdrawn; without it, each takes a place of its
        // own.
        Notifications.show(this, message.data[Notifications.ID]?.toLongOrNull()?.takeIf { it > 0 }, message.messageId.hashCode(),
            title, message.data[BODY].orEmpty(), message.data[Notifications.LINK].orEmpty())
    }

    /**
     * Notifications were read or removed on the web or another device,
     * [unread] left: the bell reads Hearth's list (within the time
     * Firebase gives a message) and the shade follows it. When the app is
     * signed out or Hearth cannot be reached now, the count alone is
     * acted on: none left clears what is shown.
     */
    private fun changedElsewhere(unread: Int) {
        val services = (application as HearthApplication).current()?.takeIf { it.signedIn() }
        val read = services != null && runBlocking {
            withTimeoutOrNull(REFRESH_MS) {
                try {
                    services.hearth.bellRefresh()
                    true
                } catch (e: CoreException) {
                    false
                }
            } ?: false
        }
        if (read && services != null) Notifications.follow(this, services.hearth) else Notifications.badge(this, unread)
    }

    private companion object {
        /** How long the list's reading may take: well inside the ten
         *  seconds Android gives a message's handling. */
        const val REFRESH_MS = 8_000L

        /** A push's words, as [handleIntent] hands them on. */
        const val TITLE = "title"
        const val BODY = "body"

        /** The key that makes a push a notification to Firebase, by its two
         *  names (ShadeDismissTest fails when a new Firebase changes them). */
        val SHOWN_BY_FIREBASE = listOf("gcm.n.e", "gcm.notification.e")
    }
}
