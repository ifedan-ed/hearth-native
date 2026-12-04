package com.danvics.hearth.accounts

import com.danvics.hearth.shared.R as SharedR
import android.content.Intent
import android.net.Uri
import android.provider.CalendarContract
import android.provider.ContactsContract
import android.provider.Settings
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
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
import com.danvics.hearth.R
import com.danvics.hearth.app.HearthApplication
import com.danvics.hearth.ui.Chevron
import com.danvics.hearth.ui.Gutter
import com.danvics.hearth.ui.HearthTopBar
import com.danvics.hearth.ui.NavRow
import com.danvics.hearth.ui.SoftCard

/**
 * Asks for the contacts and calendar permissions, then adds the account;
 * answers the action a button runs. A refusal shows [onDenied]'s state.
 */
@Composable
private fun rememberAdd(model: SystemAccountModel, onDenied: () -> Unit): () -> Unit {
    val context = LocalContext.current
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { granted ->
        if (granted.values.all { it }) model.add((context.applicationContext as HearthApplication).deviceName()) else onDenied()
    }
    return { launcher.launch(SystemAccount.permissions(context)) }
}

/** Asks for the permissions a store added since needs, then syncs. */
@Composable
private fun rememberAllow(model: SystemAccountModel): () -> Unit {
    val context = LocalContext.current
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { model.syncNow() }
    return { launcher.launch(SystemAccount.permissions(context)) }
}

/**
 * Settings, Contacts and Calendar: whether Hearth's contacts, calendars
 * and tasks are on the device, Add or Remove, Sync now, and the system
 * apps that show them. [onBack] is null where it is a place of its own.
 */
@Composable
fun ContactsCalendarScreen(model: SystemAccountModel, onBack: (() -> Unit)?) {
    if (onBack != null) BackHandler(onBack = onBack)
    val context = LocalContext.current
    val state by model.accountState.collectAsState()
    var denied by rememberSaveable { mutableStateOf(false) }
    val add = rememberAdd(model) { denied = true }
    val allow = rememberAllow(model)
    LaunchedEffect(model) { model.check() }
    Scaffold(
        topBar = { HearthTopBar(stringResource(R.string.contacts_calendar), onBack = onBack) },
        containerColor = MaterialTheme.colorScheme.background,
    ) { padding ->
        Box(Modifier.padding(padding).fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            Column(Modifier.widthIn(max = 640.dp).fillMaxSize().verticalScroll(rememberScrollState()).testTag("contacts-calendar")) {
                val s = state
                ListItem(
                    leadingContent = {
                        if (s is SystemAccountState.Working || (s is SystemAccountState.On && s.syncing)) {
                            CircularProgressIndicator(Modifier.size(24.dp), strokeWidth = 2.dp)
                        } else {
                            Icon(
                                painterResource(if (s is SystemAccountState.On) R.drawable.ic_check else R.drawable.ic_app_contacts),
                                null,
                                tint = if (s is SystemAccountState.On) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    },
                    headlineContent = { Text(stringResource(if (s is SystemAccountState.On) R.string.added else R.string.not_added)) },
                    supportingContent = when (s) {
                        is SystemAccountState.On -> ({
                            val last = when {
                                s.last == null -> stringResource(R.string.never)
                                System.currentTimeMillis() - s.last < 60_000 -> stringResource(R.string.just_now)
                                else -> android.text.format.DateUtils.getRelativeTimeSpanString(s.last).toString()
                            }
                            Column {
                                Text(s.name)
                                Text(
                                    stringResource(R.string.last_synced) + ": " + last,
                                    color = if (s.failed) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                        })
                        is SystemAccountState.Failed -> ({ Text(s.message.ifEmpty { stringResource(SharedR.string.error_offline) }, color = MaterialTheme.colorScheme.error) })
                        else -> null
                    },
                    modifier = Modifier.testTag("accounts-state"),
                )
                if (s is SystemAccountState.On) {
                    // The system's own apps, where Hearth's data now is.
                    NavRow(R.drawable.ic_app_contacts, stringResource(R.string.contacts), "accounts-contacts", trailing = { Chevron() }) {
                        openSystem(context, Intent(Intent.ACTION_VIEW, ContactsContract.Contacts.CONTENT_URI))
                    }
                    NavRow(R.drawable.ic_app_calendar, stringResource(R.string.calendar), "accounts-calendar", trailing = { Chevron() }) {
                        val now = CalendarContract.CONTENT_URI.buildUpon().appendPath("time").appendPath(System.currentTimeMillis().toString()).build()
                        openSystem(context, Intent(Intent.ACTION_VIEW, now))
                    }
                    // Tasks: OpenTasks, when installed (Android has no tasks app).
                    if (OpenTasks.AUTHORITY in SystemAccount.authorities(context)) {
                        NavRow(R.drawable.ic_app_tasks, stringResource(R.string.tasks), "accounts-tasks", trailing = { Chevron() }) {
                            context.packageManager.getLaunchIntentForPackage(OpenTasks.PACKAGE)?.let { openSystem(context, it) }
                        }
                    }
                }
                // A store added since (OpenTasks installed later) needs its
                // permissions before it can sync.
                val missing = SystemAccount.permissions(context).any {
                    androidx.core.content.ContextCompat.checkSelfPermission(context, it) != android.content.pm.PackageManager.PERMISSION_GRANTED
                }
                if (s is SystemAccountState.On && missing) {
                    ListItem(
                        headlineContent = { Text(stringResource(R.string.permission_needed)) },
                        trailingContent = { TextButton(onClick = allow, modifier = Modifier.testTag("accounts-allow")) { Text(stringResource(R.string.allow)) } },
                    )
                }
                if (denied && s !is SystemAccountState.On) {
                    ListItem(
                        headlineContent = { Text(stringResource(R.string.permission_needed)) },
                        trailingContent = {
                            TextButton(onClick = {
                                context.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null)))
                            }, modifier = Modifier.testTag("accounts-app-settings")) { Text(stringResource(R.string.open_app_settings)) }
                        },
                    )
                }
                Row(Modifier.fillMaxWidth().padding(16.dp)) {
                    when (s) {
                        is SystemAccountState.On -> {
                            OutlinedButton(onClick = model::syncNow, modifier = Modifier.weight(1f).testTag("accounts-sync")) {
                                Icon(painterResource(R.drawable.ic_sync), null)
                                Text(stringResource(R.string.sync_now), Modifier.padding(start = 8.dp))
                            }
                            Spacer(Modifier.width(12.dp))
                            OutlinedButton(
                                onClick = model::remove,
                                modifier = Modifier.weight(1f).testTag("accounts-remove"),
                                colors = ButtonDefaults.outlinedButtonColors(contentColor = MaterialTheme.colorScheme.error),
                            ) { Text(stringResource(R.string.remove)) }
                        }
                        else -> Button(
                            onClick = add,
                            enabled = s != SystemAccountState.Working,
                            modifier = Modifier.fillMaxWidth().testTag("accounts-add"),
                        ) { Text(stringResource(R.string.add)) }
                    }
                }
            }
        }
    }
}

/** Opens a system app; a device without one shows nothing. */
private fun openSystem(context: android.content.Context, intent: Intent) {
    try {
        context.startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    } catch (e: android.content.ActivityNotFoundException) {
        android.util.Log.i("hearth.accounts", "no app for ${intent.action}")
    }
}

/** Settings' row for Contacts and Calendar, with its state. */
@Composable
fun ContactsCalendarRow(model: SystemAccountModel, onOpen: () -> Unit) {
    val state by model.accountState.collectAsState()
    NavRow(
        R.drawable.ic_app_contacts, stringResource(R.string.contacts_calendar), "contacts-calendar-row",
        trailing = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    stringResource(if (state is SystemAccountState.On) R.string.added else R.string.not_added),
                    style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Chevron()
            }
        },
        // "Contacts and Calendar" beside "Not added" ran out of room at
        // large text and was cut; it wraps to a second line instead.
        wrap = true,
        onClick = onOpen,
    )
}

/**
 * Home's one-time offer after sign-in: Add (the permissions, then the
 * account) or dismiss for good. Settings keeps the same controls.
 */
@Composable
fun ContactsCalendarCard(model: SystemAccountModel, onDone: () -> Unit, onDenied: () -> Unit) {
    val state by model.accountState.collectAsState()
    val add = rememberAdd(model, onDenied)
    LaunchedEffect(state) { if (state is SystemAccountState.On) onDone() }
    SoftCard(Modifier.fillMaxWidth().padding(horizontal = Gutter, vertical = 8.dp).testTag("contacts-calendar-card")) {
        Row(Modifier.padding(start = Gutter, end = 4.dp).heightIn(min = 64.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(painterResource(R.drawable.ic_app_contacts), null, Modifier.size(24.dp), tint = MaterialTheme.colorScheme.primary)
            Spacer(Modifier.width(16.dp))
            Text(stringResource(R.string.contacts_calendar), style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f).widthIn(min = 0.dp))
            if (state == SystemAccountState.Working) {
                CircularProgressIndicator(Modifier.padding(12.dp).size(20.dp), strokeWidth = 2.dp)
            } else {
                TextButton(onClick = add, modifier = Modifier.testTag("contacts-calendar-add")) { Text(stringResource(R.string.add)) }
            }
            IconButton(onClick = { model.offerSeen(); onDone() }, modifier = Modifier.testTag("contacts-calendar-dismiss")) {
                Icon(painterResource(R.drawable.ic_close), stringResource(R.string.not_now), tint = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
    }
}
