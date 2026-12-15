package com.danvics.hearth.push

import com.danvics.hearth.app.HearthApplication
import com.danvics.hearth.core.CoreException
import com.google.firebase.messaging.FirebaseMessagingService
import com.google.firebase.messaging.RemoteMessage
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeoutOrNull

/**
 * Firebase's door into the app: a new token (kept in [Notifications.tokens]
 * for the signed-in app to give Hearth, HearthRoot), a push that
 * arrives while the app is in front (in the background Android shows
 * Hearth's notification by itself and this is not called), and Hearth's
 * silent push when notifications were read or removed somewhere (data
 * only, here in front and behind): the bell reads Hearth's list and what
 * the shade still shows of those is taken off.
 */
class PushService : FirebaseMessagingService() {
    override fun onNewToken(token: String) {
        Notifications.tokens.value = token
    }

    override fun onMessageReceived(message: RemoteMessage) {
        Notifications.badgeCount(message.data)?.let { changedElsewhere(it); return }
        val n = message.notification ?: return
        // Hearth's id of the notification keeps one from showing twice
        // and lets it be withdrawn; without it, each takes a place of its
        // own.
        Notifications.show(this, message.data["id"]?.toLongOrNull()?.takeIf { it > 0 }, message.messageId.hashCode(),
            n.title.orEmpty(), n.body.orEmpty(), message.data[Notifications.LINK].orEmpty())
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
    }
}
