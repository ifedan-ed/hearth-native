package com.danvics.hearth.talk.meet

import android.Manifest
import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.lifecycleScope
import com.danvics.hearth.core.CoreConfig
import com.danvics.hearth.core.CoreObserver
import com.danvics.hearth.core.Hearth
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.SecretStore
import com.danvics.hearth.core.meetingToken
import com.danvics.hearth.signin.ServerChoice
import com.danvics.hearth.talk.app.TalkApplication
import com.danvics.hearth.talk.ui.TalkTheme
import java.io.File
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

/**
 * A Talk meeting's link opened in Hearth Talk (App Links: Hearth's
 * assetlinks.json names Talk for /meet/...). The meeting is joined on the
 * core of the server Talk is signed in to when the link is that server's
 * (as oneself); otherwise on a core of the link's own server with nothing
 * kept, as a guest under a typed name. Closing the meeting closes this
 * screen; the chats are another activity's.
 */
class MeetingActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        val link = intent?.data?.toString()
        val token = link?.let(::meetingToken)
        val origin = intent?.data?.let { "${it.scheme}://${it.authority}" }
        if (token == null || origin == null) {
            finish()
            return
        }
        // The microphone and the camera are asked for before joining, once
        // the meeting is known to be Talk's own.
        val devices = registerForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {}
        val hearth = coreFor(origin)
        val model = ViewModelProvider(this, object : ViewModelProvider.Factory {
            @Suppress("UNCHECKED_CAST")
            override fun <T : ViewModel> create(modelClass: Class<T>): T {
                val hold = MeetingService.Hold(applicationContext, intent.data!!)
                val made = MeetingModel(hearth.meeting(token, null), LiveKitMeeting(applicationContext), hold = hold)
                hold.leaves { made.leave() }
                return made as T
            }
        })[MeetingModel::class.java]
        // Hung up from the notification: this screen is not drawn then, so
        // it could not close itself.
        lifecycleScope.launch {
            model.ui.first { it.stage == MeetingStage.Left }
            finish()
        }
        setContent {
            val ui by model.ui.collectAsState()
            val ours = ui.info?.let { it.webPage == null } == true
            LaunchedEffect(ours) {
                if (ours) devices.launch(arrayOf(Manifest.permission.RECORD_AUDIO, Manifest.permission.CAMERA))
            }
            TalkTheme("") { MeetingScreen(model, model.media, onClose = ::finish) }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        // Another meeting's link: that meeting, afresh.
        if (intent.data != this.intent?.data) {
            finish()
            startActivity(intent)
        }
    }

    /** The signed-in core when the link is Talk's server's, else a guest's. */
    private fun coreFor(origin: String): HearthInterface {
        if (ServerChoice.chosen(this) == origin) return (application as TalkApplication).services(origin).hearth
        val config = CoreConfig(
            origin = origin,
            dataDir = File(cacheDir, "meeting-guest").path,
            platform = "android",
            build = com.danvics.hearth.talk.BuildConfig.VERSION_CODE.toUInt(),
            version = com.danvics.hearth.talk.BuildConfig.VERSION_NAME,
            deviceName = android.os.Build.MODEL,
        )
        return Hearth(config, Forgotten(), Quiet)
    }

    /** A guest's core keeps no secret beyond the meeting. */
    private class Forgotten : SecretStore {
        private val kept = HashMap<String, String>()
        override fun get(key: String) = kept[key]
        override fun set(key: String, value: String) { kept[key] = value }
        override fun delete(key: String) { kept.remove(key) }
    }

    private object Quiet : CoreObserver {
        override fun folderChanged(path: String) = Unit
        override fun signedOut() = Unit
        override fun wiped() = Unit
        override fun transfersChanged() = Unit
        override fun transferProgress(id: Long, done: Long, size: Long, perSecond: Long) = Unit
        override fun transferNotice(text: String) = Unit
    }
}
