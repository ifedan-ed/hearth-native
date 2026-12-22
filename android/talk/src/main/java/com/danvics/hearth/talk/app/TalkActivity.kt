package com.danvics.hearth.talk.app

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import com.danvics.hearth.platform.CredentialManagerPasskeys
import com.danvics.hearth.signin.ServerChoice
import com.danvics.hearth.signin.ServerScreen
import com.danvics.hearth.signin.SignInReturn
import com.danvics.hearth.talk.R
import androidx.lifecycle.lifecycleScope
import com.danvics.hearth.talk.platform.Calls
import com.danvics.hearth.talk.platform.ChatNotifications
import com.danvics.hearth.talk.platform.LockedBlank
import com.danvics.hearth.talk.platform.rememberLocked
import kotlinx.coroutines.launch
import com.danvics.hearth.talk.ui.TalkTheme

/**
 * The one activity (singleTask: a call answered from its notification
 * arrives in onNewIntent). Edge to edge; everything else is Compose. With
 * no server yet it shows the Server field; the test builds' sample chats
 * open with the `hearth.talk.samples` extra (Samples).
 *
 * It is the launcher's activity, so any app can start it with any
 * extras: it acts on the ringing call's own answer token ([Calls.answer]),
 * which nothing outside this process knows, and on a message
 * notification's chat ([ChatNotifications.EXTRA_ROOM]), which opens one of
 * the person's own chats and nothing more. An address back from the
 * browser ([SignInReturn]) is taken only as the answer to a sign-in Talk
 * began itself.
 *
 * Over the lock screen it shows only while the system holds a call of
 * Talk's (ringing or live), and then only the call (LockScreen).
 */
class TalkActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        Samples.of(this, intent)?.let { parts ->
            // Before the intent's answer: the call needs them.
            OnCall.signedIn(parts)
            samples = parts
        }
        answered(intent)
        ChatNotifications.fromIntent(intent)
        // Back from signing in on the server's own page.
        SignInReturn.offer(intent, "hearthtalk")
        // Over the lock screen, and the screen on, for a call and no
        // longer: set as the system's call comes and goes.
        lifecycleScope.launch {
            Calls.connection.collect { call ->
                setShowWhenLocked(call != null)
                setTurnScreenOn(call != null)
            }
        }
        samples?.let { parts ->
            setContent { TalkTheme("") { TalkShell(parts, SAMPLE_SERVER, rememberLocked(), onSignOut = {}) } }
            return
        }
        val origin = ServerChoice.chosen(this) ?: run {
            setContent { com.danvics.hearth.ui.ToolIds { if (rememberLocked()) LockedBlank() else ServerScreen(com.danvics.hearth.ui.AppIconLayers(R.drawable.ic_launcher_background, R.drawable.ic_launcher_foreground), onKept = ::recreate) } }
            return
        }
        val core = (application as TalkApplication).services(origin)
        val passkeys = CredentialManagerPasskeys(this)
        setContent { com.danvics.hearth.ui.ToolIds { TalkRoot(core, passkeys, onServerKept = ::recreate) } }
    }

    /** The test builds' sample chats, when this launch asked for them. */
    private var samples: TalkParts? = null

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        answered(intent)
        ChatNotifications.fromIntent(intent)
        // Back from signing in on the server's own page.
        SignInReturn.offer(intent, "hearthtalk")
    }

    /**
     * Answer on the incoming call's notification: [intent] carries the
     * ringing call's token, and the shell shows the call it answers
     * ([OnCall]). The token is read once: the activity made again (a
     * rotation) answers nothing a second time. A tap on the notification
     * itself shows the ringing call, its Answer and Decline.
     */
    private fun answered(intent: Intent) {
        val ring = intent.getLongExtra(Calls.EXTRA_RING, 0L)
        if (ring != 0L) {
            intent.removeExtra(Calls.EXTRA_RING)
            Calls.ringShown.value = ring
        }
        val token = intent.getStringExtra(Calls.EXTRA_ANSWER) ?: return
        intent.removeExtra(Calls.EXTRA_ANSWER)
        Calls.answer(this, token)
    }

    private companion object {
        /** The server Settings shows for the sample chats. */
        const val SAMPLE_SERVER = "hearth.example"
    }
}
