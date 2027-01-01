package com.danvics.hearth.talk.ui

import android.Manifest
import android.app.Activity
import android.app.KeyguardManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.provider.Settings
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import com.danvics.hearth.talk.R

/** Whether the person allowed [permission]. */
fun allowed(context: Context, permission: String): Boolean =
    ContextCompat.checkSelfPermission(context, permission) == PackageManager.PERMISSION_GRANTED

/**
 * A press that needs the microphone or the camera: what it gives back runs
 * [granted] at once where [permission] is held, else after the system's
 * question. Once Android no longer asks (refused twice), a press says that
 * it is not allowed, with the way to the app's settings: never nothing.
 */
@Composable
fun rememberAsk(permission: String, granted: () -> Unit): () -> Unit {
    val context = LocalContext.current
    val activity = LocalActivity.current
    val then by rememberUpdatedState(granted)
    var refused by remember { mutableStateOf(false) }
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
        when {
            ok -> then()
            // Asked and refused: Android will ask again at the next press.
            activity != null && ActivityCompat.shouldShowRequestPermissionRationale(activity, permission) -> Unit
            else -> refused = true
        }
    }
    if (refused) NotAllowed(permission) { refused = false }
    return { if (allowed(context, permission)) then() else unlocked(activity) { launcher.launch(permission) } }
}

/** [then] once the phone is unlocked: the system's questions show only
 *  there (a call answered on the lock screen). At once when it is not locked. */
fun unlocked(activity: Activity?, then: () -> Unit) {
    val keyguard = activity?.getSystemService(KeyguardManager::class.java)
    if (activity == null || keyguard?.isKeyguardLocked != true) return then()
    keyguard.requestDismissKeyguard(activity, object : KeyguardManager.KeyguardDismissCallback() {
        override fun onDismissSucceeded() = then()
    })
}

/** The microphone or the camera is not allowed, and only the phone's own
 *  settings can change it. */
@Composable
private fun NotAllowed(permission: String, onDismiss: () -> Unit) {
    val context = LocalContext.current
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(if (permission == Manifest.permission.CAMERA) R.string.camera_not_allowed else R.string.microphone_not_allowed)) },
        confirmButton = {
            TextButton(onClick = { onDismiss(); openAppSettings(context) }, modifier = Modifier.testTag("app-settings")) { Text(stringResource(R.string.app_settings)) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.close)) } },
        modifier = Modifier.testTag("not-allowed"),
    )
}

/** Talk's page in the phone's settings (its permissions are there). */
private fun openAppSettings(context: Context) {
    context.startActivity(
        Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
    )
}
