package com.danvics.hearth.settings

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
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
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

/** Settings: the account, connecting the device for sync, signing out. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SettingsScreen(account: Account, connect: ConnectModel, onSignOut: () -> Unit, onBack: () -> Unit) {
    BackHandler(onBack = onBack)
    var confirm by rememberSaveable { mutableStateOf(false) }
    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(stringResource(R.string.settings)) },
                navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.back)) } },
            )
        },
    ) { padding ->
        // On a tablet the settings keep a readable width, in the middle.
        Box(Modifier.padding(padding).fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            Column(Modifier.widthIn(max = 640.dp).fillMaxSize().verticalScroll(rememberScrollState()).testTag("settings")) {
                Section(R.string.account)
                ListItem(
                    leadingContent = { Icon(painterResource(R.drawable.ic_account), null) },
                    headlineContent = { Text(account.displayName) },
                    supportingContent = { Text(account.username) },
                )
                ListItem(overlineContent = { Text(stringResource(R.string.instance)) }, headlineContent = { Text(account.instanceName) })
                HorizontalDivider()
                Section(R.string.sync)
                SyncItem(connect)
                HorizontalDivider()
                ListItem(overlineContent = { Text(stringResource(R.string.version)) }, headlineContent = { Text("${BuildConfig.VERSION_NAME} (${BuildConfig.VERSION_CODE})") })
                OutlinedButton(
                    onClick = { confirm = true },
                    modifier = Modifier.fillMaxWidth().padding(16.dp).testTag("sign-out"),
                    colors = ButtonDefaults.outlinedButtonColors(contentColor = MaterialTheme.colorScheme.error),
                ) {
                    Icon(painterResource(R.drawable.ic_logout), null)
                    Text(stringResource(R.string.sign_out), Modifier.padding(start = 8.dp))
                }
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
            dismissButton = { TextButton(onClick = { confirm = false }) { Text(stringResource(R.string.cancel)) } },
        )
    }
}

@Composable
private fun Section(title: Int) {
    Text(
        stringResource(title),
        style = MaterialTheme.typography.titleSmall,
        color = MaterialTheme.colorScheme.primary,
        modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 16.dp, bottom = 4.dp),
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
            trailingContent = { TextButton(onClick = connect::cancel) { Text(stringResource(R.string.cancel)) } },
        )
        else -> ListItem(
            leadingContent = { Icon(painterResource(R.drawable.ic_sync), null) },
            headlineContent = { Text(stringResource(R.string.connect_device)) },
            supportingContent = when (s) {
                ConnectState.Denied -> ({ Text(stringResource(R.string.connect_denied)) })
                ConnectState.Expired -> ({ Text(stringResource(R.string.connect_expired)) })
                ConnectState.NoBrowser -> ({ Text(stringResource(R.string.no_browser)) })
                is ConnectState.Failed -> ({ Text(s.message.ifEmpty { stringResource(R.string.error_offline) }) })
                else -> null
            },
            modifier = Modifier.clickable(onClick = start).testTag("connect"),
        )
    }
}
