package com.danvics.hearth.push

import com.google.firebase.messaging.FirebaseMessagingService
import com.google.firebase.messaging.RemoteMessage

/**
 * Firebase's door into the app: a new token (kept in [Notifications.tokens]
 * for the signed-in app to give Hearth, HearthRoot), and a push that
 * arrives while the app is in front (in the background Android shows
 * Hearth's notification by itself and this is not called).
 */
class PushService : FirebaseMessagingService() {
    override fun onNewToken(token: String) {
        Notifications.tokens.value = token
    }

    override fun onMessageReceived(message: RemoteMessage) {
        val n = message.notification ?: return
        // Hearth's id of the notification keeps one from showing twice;
        // without it, each takes a place of its own.
        val id = message.data["id"]?.toLongOrNull()?.toInt() ?: message.messageId.hashCode()
        Notifications.show(this, id, n.title.orEmpty(), n.body.orEmpty(), message.data[Notifications.LINK].orEmpty())
    }
}
