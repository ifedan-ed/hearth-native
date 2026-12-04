package com.danvics.hearth.settings

import com.danvics.hearth.shared.R as SharedR
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ListItem
import androidx.compose.foundation.clickable
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.files.EntryText

/**
 * Settings' Offline section: the bytes files kept offline and opened
 * ones take on the device, Only on Wi-Fi (downloads that keep files wait
 * for an unmetered network), and Remove all downloads (asked once). The
 * core holds all three ([HearthInterface.copiesSize],
 * offlineWifiOnly, removeAllDownloads); [wake] starts the transfers a
 * change lets go.
 */
@Composable
fun OfflineSection(core: HearthInterface, wake: () -> Unit) {
    var used by remember { mutableStateOf(read { core.copiesSize().sum() } ?: 0L) }
    var wifiOnly by remember { mutableStateOf(read { core.offlineWifiOnly() } ?: false) }
    var confirm by rememberSaveable { mutableStateOf(false) }
    ListItem(
        leadingContent = { androidx.compose.material3.Icon(painterResource(R.drawable.ic_download), null) },
        headlineContent = { Text(stringResource(R.string.storage_used)) },
        trailingContent = { Text(EntryText.size(used), style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurfaceVariant) },
        colors = ListItemDefaults.colors(containerColor = Color.Transparent),
        modifier = Modifier.testTag("offline-used"),
    )
    ListItem(
        leadingContent = { androidx.compose.material3.Icon(painterResource(R.drawable.ic_sync), null) },
        headlineContent = { Text(stringResource(R.string.wifi_only)) },
        trailingContent = {
            Switch(
                checked = wifiOnly,
                onCheckedChange = { on ->
                    if (read { core.setOfflineWifiOnly(on) } != null) {
                        wifiOnly = on
                        if (!on) wake()
                    }
                },
                modifier = Modifier.testTag("wifi-only"),
            )
        },
        colors = ListItemDefaults.colors(containerColor = Color.Transparent),
    )
    // A row like the others, in the danger colour (Google's Settings: an
    // action is a row, not a button standing in the list).
    val danger = if (used > 0) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurface.copy(alpha = 0.38f)
    ListItem(
        leadingContent = { androidx.compose.material3.Icon(painterResource(R.drawable.ic_delete), null, tint = danger) },
        headlineContent = { Text(stringResource(R.string.remove_all_downloads), color = danger) },
        colors = ListItemDefaults.colors(containerColor = Color.Transparent),
        modifier = Modifier.clickable(enabled = used > 0) { confirm = true }.testTag("remove-downloads"),
    )
    if (confirm) {
        AlertDialog(
            onDismissRequest = { confirm = false },
            title = { Text(stringResource(R.string.remove_all_downloads_confirm)) },
            confirmButton = {
                TextButton(onClick = {
                    confirm = false
                    read { core.removeAllDownloads() }
                    used = read { core.copiesSize().sum() } ?: 0L
                }, Modifier.testTag("remove-downloads-confirm")) { Text(stringResource(R.string.remove)) }
            },
            dismissButton = { TextButton(onClick = { confirm = false }) { Text(stringResource(SharedR.string.cancel)) } },
        )
    }
}

/** [block] on the core; null when the session ended under it. */
private inline fun <T> read(block: () -> T): T? = try {
    block()
} catch (e: CoreException) {
    null
}
