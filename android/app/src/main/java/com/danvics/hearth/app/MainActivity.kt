package com.danvics.hearth.app

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import com.danvics.hearth.platform.CredentialManagerPasskeys

/**
 * The one activity. Edge to edge (the system bars over the app's own
 * surfaces); everything else is Compose, in [HearthRoot].
 */
class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        Timings.mark("start-activity")
        val services = (application as HearthApplication).services(LaunchOrigin.of(intent))
        val passkeys = CredentialManagerPasskeys(this)
        setContent { HearthRoot(services, passkeys) }
    }
}
