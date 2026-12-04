package com.danvics.hearth.handoff

import android.app.Activity
import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.lifecycleScope
import com.danvics.hearth.R
import com.danvics.hearth.app.HearthApplication
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.shared.R as SharedR
import com.danvics.hearth.signin.Handoff
import com.danvics.hearth.ui.Avatar
import com.danvics.hearth.ui.HearthTheme
import kotlinx.coroutines.launch

/**
 * Hearth's side of Hearth Talk's sign-in handoff (Handoff): a sheet with
 * "Sign in to <app>", the account it signs in as (photo, name, server),
 * Allow and Cancel. Allow asks Hearth (the server),
 * through this device's session, for a one-time code for the asking app's
 * own session (app_handoff) and returns it in the result; nothing else
 * leaves Hearth. Only apps holding the signature permission reach this
 * activity (the manifest), and only Hearth Talk is answered: another
 * caller, Hearth not signed in, or Talk on another server than Hearth's
 * is refused at once (no sheet, no code).
 */
class HandoffActivity : ComponentActivity() {
    @OptIn(ExperimentalMaterial3Api::class)
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val services = (application as HearthApplication).current()
        val signedIn = services?.let { s -> s.hearth.account() ?: runCatching { s.hearth.restoreKept() }.getOrNull() }
        val sameServer = Handoff.sameServer(intent.getStringExtra(Handoff.EXTRA_SERVER), services?.origin)
        if (callingPackage != TALK || services == null || signedIn == null || !sameServer) {
            finishWith(null)
            return
        }
        val host = java.net.URI(services.origin).host ?: services.origin
        val label = packageManager.getApplicationLabel(packageManager.getApplicationInfo(TALK, 0)).toString()
        setContent {
            HearthTheme(primary = signedIn.primary) {
                var busy by remember { mutableStateOf(false) }
                ModalBottomSheet(onDismissRequest = { finishWith(null) }, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
                    Column(Modifier.fillMaxWidth().padding(horizontal = 24.dp).padding(bottom = 24.dp).testTag("handoff"), verticalArrangement = Arrangement.spacedBy(16.dp)) {
                        Text(stringResource(R.string.sign_in_to, label), style = MaterialTheme.typography.titleLarge)
                        // Who Talk will be signed in as, and where.
                        Row(verticalAlignment = androidx.compose.ui.Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                            Avatar(signedIn.displayName, 40.dp)
                            Column {
                                Text(signedIn.displayName, style = MaterialTheme.typography.titleMedium)
                                Text(host, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                            }
                        }
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp, androidx.compose.ui.Alignment.End)) {
                            TextButton(onClick = { finishWith(null) }, enabled = !busy, modifier = Modifier.height(48.dp).testTag("handoff-cancel")) {
                                Text(stringResource(SharedR.string.cancel))
                            }
                            Button(onClick = {
                                busy = true
                                lifecycleScope.launch {
                                    val code = try {
                                        services.hearth.appHandoff(CLIENT)
                                    } catch (e: CoreException) {
                                        null
                                    }
                                    finishWith(code)
                                }
                            }, enabled = !busy, modifier = Modifier.height(48.dp).testTag("handoff-allow")) {
                                Text(stringResource(R.string.allow))
                            }
                        }
                    }
                }
            }
        }
    }

    /** Returns [code] to Hearth Talk (or nothing: cancelled or refused). */
    private fun finishWith(code: String?) {
        if (code == null) setResult(Activity.RESULT_CANCELED) else setResult(Activity.RESULT_OK, Intent().putExtra(Handoff.EXTRA_CODE, code))
        finish()
    }

    private companion object {
        /** The one app that may ask, and the client name its session gets. */
        const val TALK = "com.danvics.hearth.talk"
        const val CLIENT = "talk"
    }
}
