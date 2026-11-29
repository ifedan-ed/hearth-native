package com.danvics.hearth.updates

import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R

/**
 * Settings' "Update available" row (label and control only): the offered
 * version, and Update, a spinner while it downloads, or "Update failed"
 * with Update again. Nothing shows when there is no update.
 */
@Composable
fun UpdateRow(model: UpdateModel) {
    val state by model.update.collectAsState()
    val (update, failed, busy) = when (val s = state) {
        UpdateState.None -> return
        is UpdateState.Available -> Triple(s.update, false, false)
        is UpdateState.Failed -> Triple(s.update, true, false)
        is UpdateState.Downloading -> Triple(s.update, false, true)
        is UpdateState.Installing -> Triple(s.update, false, true)
    }
    ListItem(
        leadingContent = { Icon(painterResource(R.drawable.ic_download), null, tint = MaterialTheme.colorScheme.primary) },
        headlineContent = { Text(stringResource(if (failed) R.string.update_failed else R.string.update_available)) },
        supportingContent = { Text("${update.version} (${update.build})") },
        trailingContent = {
            if (busy) {
                CircularProgressIndicator(Modifier.padding(4.dp).size(24.dp).testTag("update-busy"), strokeWidth = 2.dp)
            } else {
                Button(onClick = model::install, modifier = Modifier.testTag("update-install")) {
                    Text(stringResource(R.string.update_install))
                }
            }
        },
        modifier = Modifier.testTag("update"),
    )
}
