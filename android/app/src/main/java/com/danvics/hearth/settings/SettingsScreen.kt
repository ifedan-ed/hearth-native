package com.danvics.hearth.settings

import com.danvics.hearth.shared.R as SharedR
import android.content.ActivityNotFoundException
import android.os.Build
import androidx.activity.compose.BackHandler
import androidx.browser.customtabs.CustomTabsIntent
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.ui.graphics.Color
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.foundation.layout.Row
import com.danvics.hearth.ui.Avatar
import com.danvics.hearth.ui.Chevron
import com.danvics.hearth.ui.HearthTopBar
import com.danvics.hearth.ui.NavRow
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import com.danvics.hearth.BuildConfig
import com.danvics.hearth.R
import com.danvics.hearth.core.Account

/** Settings: the account, Hearth in the system's Files app, Hearth's
 *  contacts and calendars on the device ([contactsCalendar]'s row),
 *  files kept offline ([offline]: OfflineSection), the Copilot's
 *  Show steps ([copilot], when the account has it), read aloud's voice
 *  and speed ([reader]: ReaderSettings),
 *  connecting the device for sync ([connect]; tablets only), the version with an update on offer
 *  above it ([update]'s row), Report a problem ([report]: ReportRow),
 *  signing out. [onBack] is null where Settings is
 *  a place of its own (the tablets' sidebar). */
@Composable
fun SettingsScreen(
    account: Account,
    connect: ConnectModel?,
    onSignOut: () -> Unit,
    onFilesApp: () -> Unit,
    onBack: (() -> Unit)?,
    update: @Composable () -> Unit,
    report: @Composable () -> Unit,
    offline: @Composable () -> Unit,
    copilot: (@Composable () -> Unit)? = null,
    reader: (@Composable () -> Unit)?,
    contactsCalendar: @Composable () -> Unit,
) {
    if (onBack != null) BackHandler(onBack = onBack)
    var confirm by rememberSaveable { mutableStateOf(false) }
    Scaffold(
        topBar = { HearthTopBar(stringResource(R.string.settings), onBack = onBack) },
        containerColor = MaterialTheme.colorScheme.background,
    ) { padding ->
        // On a tablet the settings keep a readable width, in the middle.
        Box(Modifier.padding(padding).fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            Column(Modifier.widthIn(max = 640.dp).fillMaxSize().verticalScroll(rememberScrollState()).testTag("settings")) {
                // The account: who is signed in, on which Hearth.
                Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                    Avatar(account.displayName.ifEmpty { account.username }, 56.dp)
                    Column(Modifier.padding(start = 16.dp)) {
                        Text(account.displayName.ifEmpty { account.username }, style = MaterialTheme.typography.titleMedium)
                        Text(account.username + " · " + account.instanceName, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                }
                Section(R.string.files)
                NavRow(R.drawable.ic_app_files, stringResource(R.string.in_files_app), "files-app", trailing = { Chevron() }, onClick = onFilesApp)
                contactsCalendar()
                Section(R.string.offline_files)
                offline()
                if (copilot != null) {
                    Section(R.string.copilot)
                    copilot()
                }
                if (reader != null) {
                    Section(R.string.reader)
                    reader()
                }
                // Phones have no Sync section: nothing on a phone uses the
                // device's sync token yet (offline files, the Files app's
                // provider and the transfers go on the app's session).
                if (connect != null) {
                    Section(R.string.sync)
                    SyncItem(connect)
                }
                update()
                ListItem(
                    headlineContent = { Text(stringResource(R.string.version)) },
                    trailingContent = { Text("${BuildConfig.VERSION_NAME} (${BuildConfig.VERSION_CODE})", style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurfaceVariant) },
                    colors = ListItemDefaults.colors(containerColor = Color.Transparent),
                )
                report()
                // Sign out as a row in the danger colour, as Google's
                // account settings end; asked once.
                ListItem(
                    leadingContent = { Icon(painterResource(R.drawable.ic_logout), null, tint = MaterialTheme.colorScheme.error) },
                    headlineContent = { Text(stringResource(R.string.sign_out), color = MaterialTheme.colorScheme.error) },
                    colors = ListItemDefaults.colors(containerColor = Color.Transparent),
                    modifier = Modifier.clickable { confirm = true }.testTag("sign-out"),
                )
            }
        }
    }
    if (confirm) {
        AlertDialog(
            onDismissRequest = { confirm = false },
            title = { Text(stringResource(R.string.sign_out_confirm)) },
            confirmButton = {
                TextButton(onClick = { confirm = false; onSignOut() }, Modifier.testTag("sign-out-confirm")) { Text(stringResource(R.string.sign_out)) }
            },
            dismissButton = { TextButton(onClick = { confirm = false }) { Text(stringResource(SharedR.string.cancel)) } },
        )
    }
}

@Composable
private fun Section(title: Int) {
    Text(
        stringResource(title),
        style = MaterialTheme.typography.titleSmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 20.dp, bottom = 4.dp),
    )
}

/** Connect this device: the state, and the control that fits it. */
@Composable
private fun SyncItem(connect: ConnectModel) {
    val context = LocalContext.current
    val state by connect.connect.collectAsState()
    val start = {
        connect.start(Build.MODEL) { url ->
            try {
                CustomTabsIntent.Builder().build().launchUrl(context, url.toUri())
                true
            } catch (e: ActivityNotFoundException) {
                false
            }
        }
    }
    when (val s = state) {
        is ConnectState.Connected -> ListItem(
            leadingContent = { Icon(painterResource(R.drawable.ic_check), null, tint = MaterialTheme.colorScheme.primary) },
            headlineContent = { Text(stringResource(R.string.connected)) },
            supportingContent = { Text(s.deviceId) },
            modifier = Modifier.testTag("sync-connected"),
        )
        is ConnectState.Waiting -> ListItem(
            leadingContent = { CircularProgressIndicator(Modifier.padding(2.dp), strokeWidth = 2.dp) },
            headlineContent = { Text(stringResource(R.string.connecting)) },
            supportingContent = if (s.code.isNotEmpty()) ({ Text(s.code, style = MaterialTheme.typography.titleMedium) }) else null,
            trailingContent = { TextButton(onClick = connect::cancel) { Text(stringResource(SharedR.string.cancel)) } },
        )
        else -> ListItem(
            leadingContent = { Icon(painterResource(R.drawable.ic_sync), null) },
            headlineContent = { Text(stringResource(R.string.connect_device)) },
            supportingContent = when (s) {
                ConnectState.Denied -> ({ Text(stringResource(R.string.connect_denied)) })
                ConnectState.Expired -> ({ Text(stringResource(R.string.connect_expired)) })
                ConnectState.NoBrowser -> ({ Text(stringResource(R.string.no_browser)) })
                is ConnectState.Failed -> ({ Text(s.message.ifEmpty { stringResource(SharedR.string.error_offline) }) })
                else -> null
            },
            modifier = Modifier.clickable(onClick = start).testTag("connect"),
        )
    }
}
