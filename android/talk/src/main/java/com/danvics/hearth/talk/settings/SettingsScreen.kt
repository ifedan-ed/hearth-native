package com.danvics.hearth.talk.settings

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.Settings
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import android.app.NotificationManager
import android.os.Build
import androidx.lifecycle.compose.LifecycleResumeEffect
import com.danvics.hearth.talk.BuildConfig
import com.danvics.hearth.talk.platform.Calls
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.ui.Avatar
import com.danvics.hearth.talk.ui.talkColours

/**
 * Settings: the account (name and server), Notifications (the system's
 * page for the app's channels), Hearth (the other app, or its page when
 * it is not installed) and Sign out (both apps: they share the session).
 */
@Composable
fun SettingsScreen(
    accountName: String,
    accountPicture: (suspend () -> String?)?,
    server: String,
    contentPadding: PaddingValues,
    onSignOut: () -> Unit,
    settings: com.danvics.hearth.talk.platform.TalkSettings,
    /** The phone recognises speech on the device (else no transcribe setting). */
    canTranscribe: Boolean,
) {
    val c = talkColours
    val context = LocalContext.current
    var confirm by remember { mutableStateOf(false) }
    Column(
        Modifier.fillMaxSize().background(c.page).verticalScroll(rememberScrollState()).statusBarsPadding()
            .padding(bottom = contentPadding.calculateBottomPadding()).testTag("settings"),
    ) {
        Text(stringResource(R.string.settings), fontSize = 28.sp, color = c.text, modifier = Modifier.padding(start = 24.dp, top = 24.dp, bottom = 16.dp))
        Row(
            Modifier.padding(horizontal = 16.dp).fillMaxWidth().background(c.low, RoundedCornerShape(20.dp)).padding(16.dp).testTag("settings-account"),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Avatar(accountName, 56.dp, accountPicture?.let { "account" }, { accountPicture?.invoke() })
            Spacer(Modifier.width(16.dp))
            Column {
                Text(accountName, style = MaterialTheme.typography.titleMedium, color = c.text)
                Text(server, style = MaterialTheme.typography.bodyMedium, color = c.muted)
            }
        }
        Spacer(Modifier.padding(top = 16.dp))
        // Read again on the way back from the phone's settings.
        var rings by remember { mutableStateOf(true) }
        var fullScreen by remember { mutableStateOf(true) }
        LifecycleResumeEffect(Unit) {
            rings = context.getSystemService(NotificationManager::class.java)?.areNotificationsEnabled() == true && Calls.ringsVisibly(context)
            fullScreen = Calls.ringsFullScreen(context)
            onPauseOrDispose {}
        }
        Row_(R.drawable.ic_notifications, stringResource(R.string.notifications), "settings-notifications", off = !rings) { openNotifications(context) }
        if (!fullScreen) Row_(R.drawable.ic_calls, stringResource(R.string.full_screen_calls), "settings-full-screen", off = true) { openFullScreen(context) }
        var previews by remember { mutableStateOf(settings.linkPreviews) }
        Toggle(R.drawable.ic_link, stringResource(R.string.previews_setting), "settings-previews", previews) { previews = it; settings.linkPreviews = it }
        if (canTranscribe) {
            var transcribe by remember { mutableStateOf(settings.transcribe) }
            Toggle(R.drawable.ic_text_words, stringResource(R.string.transcribe_setting), "settings-transcribe", transcribe) {
                transcribe = it; settings.transcribe = it
            }
        }
        Row_(R.drawable.ic_open, stringResource(R.string.open_hearth), "settings-hearth") { openHearth(context) }
        Row_(R.drawable.ic_logout, stringResource(R.string.sign_out), "settings-sign-out", danger = true) { confirm = true }
        Text(
            "${stringResource(R.string.version)} ${BuildConfig.VERSION_NAME} (${BuildConfig.VERSION_CODE})",
            style = MaterialTheme.typography.bodySmall, color = c.muted, modifier = Modifier.padding(24.dp),
        )
    }
    if (confirm) {
        AlertDialog(
            onDismissRequest = { confirm = false },
            title = { Text(stringResource(R.string.sign_out_confirm)) },
            confirmButton = {
                TextButton(onClick = { confirm = false; onSignOut() }, modifier = Modifier.testTag("sign-out-confirm")) {
                    Text(stringResource(R.string.sign_out), color = MaterialTheme.colorScheme.error)
                }
            },
            dismissButton = { TextButton(onClick = { confirm = false }) { Text(stringResource(com.danvics.hearth.shared.R.string.cancel)) } },
        )
    }
}

/** One 56 dp row: the icon in the muted colour, the label, and Off where
 *  what it opens is turned off. */
@Composable
private fun Row_(icon: Int, label: String, tag: String, danger: Boolean = false, off: Boolean = false, onClick: () -> Unit) {
    val c = talkColours
    val colour = if (danger) MaterialTheme.colorScheme.error else c.text
    Row(
        Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable(onClick = onClick).padding(horizontal = 24.dp).testTag(tag),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(painterResource(icon), null, tint = if (danger) colour else c.muted)
        Spacer(Modifier.width(20.dp))
        Text(label, style = MaterialTheme.typography.bodyLarge, color = colour, modifier = Modifier.weight(1f))
        if (off) Text(stringResource(R.string.off), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.error)
    }
}

/** One 56 dp row with a switch: the icon, the label, the switch. */
@Composable
private fun Toggle(icon: Int, label: String, tag: String, on: Boolean, onChange: (Boolean) -> Unit) {
    val c = talkColours
    Row(
        Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable { onChange(!on) }.padding(horizontal = 24.dp).testTag(tag),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(painterResource(icon), null, tint = c.muted)
        Spacer(Modifier.width(20.dp))
        Text(label, style = MaterialTheme.typography.bodyLarge, color = c.text, modifier = Modifier.weight(1f))
        androidx.compose.material3.Switch(on, onChange)
    }
}

/** The system's notification settings for the app. */
private fun openNotifications(context: Context) {
    context.startActivity(
        Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
    )
}

/** The system's page where a call may take the locked phone's whole screen. */
private fun openFullScreen(context: Context) {
    if (Build.VERSION.SDK_INT < 34) return
    context.startActivity(
        Intent(Settings.ACTION_MANAGE_APP_USE_FULL_SCREEN_INTENT, Uri.fromParts("package", context.packageName, null)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
    )
}

/** Hearth itself when installed, else its page on Hearth (Get the apps). */
private fun openHearth(context: Context) {
    val launch = context.packageManager.getLaunchIntentForPackage(HEARTH_PACKAGE)
    val intent = launch ?: Intent(Intent.ACTION_VIEW, Uri.parse("market://details?id=$HEARTH_PACKAGE"))
    runCatching { context.startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
}

/** Hearth's own app (one signature with Talk: they share the account). */
const val HEARTH_PACKAGE = "com.danvics.hearth"
