package com.danvics.hearth.platform

import android.content.Context
import android.util.Log
import com.google.firebase.FirebaseApp
import com.google.firebase.FirebaseOptions
import com.google.firebase.messaging.FirebaseMessaging
import kotlin.coroutines.resume
import kotlinx.coroutines.suspendCancellableCoroutine

/**
 * Push for both apps: Firebase Cloud Messaging carries Hearth's pushes to
 * an Android phone (Hearth sends straight to FCM, never through a relay).
 * Firebase is set up here from the build's own values instead of by
 * Google's Gradle plugin and its start-up provider (removed in the
 * manifests): the values come from google-services.json at build time
 * (hearth.push), and a build made without them (the lanes' test builds)
 * has no push and asks Firebase for nothing.
 */
object Push {
    private const val TAG = "hearth.push"

    /** Firebase's values for this app, from BuildConfig. */
    data class Settings(val appId: String, val apiKey: String, val projectId: String, val senderId: String) {
        /** Whether the build has push at all. */
        val on: Boolean get() = appId.isNotEmpty()
    }

    /**
     * Sets Firebase up, once per process, before anything of Firebase is
     * used: in Application.onCreate, since a push starts the app's
     * process at its messaging service with no screen. False when the
     * build has no push.
     */
    fun start(context: Context, settings: Settings): Boolean {
        if (!settings.on) return false
        if (FirebaseApp.getApps(context).isEmpty()) {
            FirebaseApp.initializeApp(
                context,
                FirebaseOptions.Builder()
                    .setApplicationId(settings.appId)
                    .setApiKey(settings.apiKey)
                    .setProjectId(settings.projectId)
                    .setGcmSenderId(settings.senderId)
                    .build(),
            )
        }
        return true
    }

    /** Whether [start] set Firebase up in this process. */
    fun on(context: Context): Boolean = FirebaseApp.getApps(context).isNotEmpty()

    /** The device's FCM token for this app; null when the build has no
     *  push or Google's services gave none (no network yet, no Play
     *  services): the messaging service hears of one later (onNewToken). */
    suspend fun token(context: Context): String? {
        if (!on(context)) return null
        return suspendCancellableCoroutine { c ->
            FirebaseMessaging.getInstance().token.addOnCompleteListener { t ->
                if (!t.isSuccessful) Log.i(TAG, "no token: ${t.exception?.javaClass?.simpleName}")
                c.resume(if (t.isSuccessful) t.result else null)
            }
        }
    }
}
