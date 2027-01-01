package com.danvics.hearth.talk.platform

import com.google.firebase.messaging.FirebaseMessagingService
import com.google.firebase.messaging.RemoteMessage
import org.json.JSONObject
import com.danvics.hearth.talk.app.TalkApplication

/**
 * Firebase's door into Hearth Talk: what rings a closed app and tells of
 * new messages. A new token goes to [CallPush.tokenChanged] (the
 * signed-in Talk gives it to Hearth); a push's data, as JSON, is a chat's
 * (ChatNotifications: new messages, or the chat read) or a call's
 * (CallPush: the system's call handling rings). Hearth sends both as data
 * alone, so this runs with the app closed.
 */
class TalkPushService : FirebaseMessagingService() {
    override fun onNewToken(token: String) {
        CallPush.tokenChanged(this, token)
    }

    /** Nobody signed in: a push still on its way when the session ended, or
     *  of a session that ended with Hearth out of reach. It is for whoever
     *  was signed in: nothing shows or rings. */
    override fun onMessageReceived(message: RemoteMessage) {
        if (!(applicationContext as TalkApplication).hasKeptSession()) return
        val payload = JSONObject(message.data as Map<*, *>).toString()
        if (!ChatNotifications.received(this, payload)) CallPush.received(this, payload)
    }
}
