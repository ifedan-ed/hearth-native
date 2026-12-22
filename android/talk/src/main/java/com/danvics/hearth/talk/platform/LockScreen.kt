package com.danvics.hearth.talk.platform

import android.app.KeyguardManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LifecycleResumeEffect

/**
 * Hearth Talk and the lock screen. The window shows over the lock screen
 * (and turns the screen on) only while the system holds a call of Talk's,
 * ringing or live: the activity sets that as calls come and go
 * (TalkActivity), never the manifest. While the lock screen is up, the
 * app draws the call and nothing else: no chats, no messages, no
 * settings, until the person unlocks.
 */
object LockScreen {
    /** What the app draws. */
    enum class View {
        /** Not locked: the app as it is. */
        App,
        /** Locked, a call on the screen: the call. */
        Call,
        /** A call ringing, locked or opened: its name, Answer and Decline. */
        Ringing,
        /** Locked, no call: nothing of the account. */
        Nothing,
    }

    /** The one rule: [locked] the lock screen is up; [onCall] a call is on
     *  the screen; [ringing] the system holds a ringing call of Talk's;
     *  [shown] that call is to show in the app itself, not locked too. */
    fun view(locked: Boolean, onCall: Boolean, ringing: Boolean, shown: Boolean = false): View = when {
        !locked -> if (ringing && shown && !onCall) View.Ringing else View.App
        onCall -> View.Call
        ringing -> View.Ringing
        else -> View.Nothing
    }
}

/**
 * Whether the lock screen is up (the keyguard showing, with or without a
 * PIN), read when the screen goes on or off, the person unlocks, and the
 * activity resumes.
 */
@Composable
fun rememberLocked(): Boolean {
    val context = LocalContext.current
    val keyguard = remember(context) { context.getSystemService(KeyguardManager::class.java) }
    var locked by remember { mutableStateOf(keyguard?.isKeyguardLocked == true) }
    DisposableEffect(context) {
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(c: Context, i: Intent) {
                locked = keyguard?.isKeyguardLocked == true
            }
        }
        val changes = IntentFilter().apply {
            addAction(Intent.ACTION_SCREEN_OFF)
            addAction(Intent.ACTION_SCREEN_ON)
            addAction(Intent.ACTION_USER_PRESENT)
        }
        // The system's own broadcasts: no other app's reach this receiver.
        ContextCompat.registerReceiver(context, receiver, changes, ContextCompat.RECEIVER_NOT_EXPORTED)
        onDispose { context.unregisterReceiver(receiver) }
    }
    LifecycleResumeEffect(keyguard) {
        locked = keyguard?.isKeyguardLocked == true
        onPauseOrDispose {}
    }
    return locked
}

/** What stands in for a screen that is not shown over the lock screen. */
@Composable
fun LockedBlank() {
    Box(Modifier.fillMaxSize().background(Color(0xFF101214)).testTag("locked"))
}
