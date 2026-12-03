package com.danvics.hearth.talk.app

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.danvics.hearth.platform.CredentialManagerPasskeys
import com.danvics.hearth.signin.ServerChoice
import com.danvics.hearth.signin.ServerScreen
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.platform.Calls
import com.danvics.hearth.talk.ui.TalkTheme

/**
 * The one activity (singleTask: a call answered from its notification
 * arrives in onNewIntent). Edge to edge; everything else is Compose. With
 * no server yet it shows the Server field; the test builds' sample chats
 * open with the `hearth.talk.samples` extra (Samples).
 */
class TalkActivity : ComponentActivity() {
    /** A call answered from the system (its notification), for the shell. */
    private var answer by mutableStateOf<CallArgs?>(null)

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        answer = answered(intent)
        Samples.of(this, intent)?.let { parts ->
            setContent { TalkTheme("") { TalkShell(parts, SAMPLE_SERVER, answer, onSignOut = {}) } }
            return
        }
        val origin = ServerChoice.chosen(this) ?: run {
            setContent { ServerScreen(com.danvics.hearth.ui.AppIconLayers(R.drawable.ic_launcher_background, R.drawable.ic_launcher_foreground), onKept = ::recreate) }
            return
        }
        val core = (application as TalkApplication).services(origin)
        val passkeys = CredentialManagerPasskeys(this)
        setContent { TalkRoot(core, passkeys, answer, onServerKept = ::recreate) }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        answered(intent)?.let { answer = it }
    }

    /** The call [intent] answers (Answer on the incoming call's notification). */
    private fun answered(intent: Intent): CallArgs? {
        if (!intent.getBooleanExtra(Calls.EXTRA_ANSWER, false)) return null
        Calls.stopRinging(this)
        Calls.connection.value?.setActive()
        return CallArgs(
            intent.getLongExtra(Calls.EXTRA_ROOM, 0), intent.getStringExtra(Calls.EXTRA_NAME).orEmpty(),
            intent.getBooleanExtra(Calls.EXTRA_VIDEO, false), intent.getLongExtra(Calls.EXTRA_CALL, 0),
        )
    }

    private companion object {
        /** The server Settings shows for the sample chats. */
        const val SAMPLE_SERVER = "hearth.example"
    }
}
