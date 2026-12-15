package com.danvics.hearth.talk.platform

import com.google.firebase.messaging.FirebaseMessagingService
import com.google.firebase.messaging.RemoteMessage
import org.json.JSONObject

/**
 * Firebase's door into Hearth Talk: what rings a closed app. A new token
 * goes to [CallPush.tokenChanged] (the signed-in Talk gives it to Hearth);
 * a push's data goes to [CallPush.received] as JSON, where the core reads
 * the call and the system's call handling rings. Hearth sends call pushes
 * as data alone at high priority, so this runs with the app closed.
 */
class TalkPushService : FirebaseMessagingService() {
    override fun onNewToken(token: String) {
        CallPush.tokenChanged(this, token)
    }

    override fun onMessageReceived(message: RemoteMessage) {
        CallPush.received(this, JSONObject(message.data as Map<*, *>).toString())
    }
}
