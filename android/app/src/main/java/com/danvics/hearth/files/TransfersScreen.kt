package com.danvics.hearth.files

import com.danvics.hearth.shared.R as SharedR
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.core.PendingChange
import com.danvics.hearth.core.Resolution
import com.danvics.hearth.core.TransferInfo
import com.danvics.hearth.core.TransferKind
import com.danvics.hearth.core.TransferState

/** Uploads and downloads, conflicts to settle, and changes Hearth refused. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TransfersScreen(model: TransfersModel, onClose: () -> Unit) {
    BackHandler(onBack = onClose)
    val progress by model.progress.collectAsState()
    val speed by model.speed.collectAsState()
    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(stringResource(R.string.transfers)) },
                navigationIcon = { IconButton(onClick = onClose, modifier = Modifier.testTag("transfers-close")) { Icon(painterResource(R.drawable.ic_arrow_back), stringResource(SharedR.string.back)) } },
            )
        },
    ) { padding ->
        val empty = model.transfers.isEmpty() && model.refused.isEmpty()
        if (empty) {
            Column(Modifier.padding(padding).fillMaxSize(), verticalArrangement = Arrangement.Center, horizontalAlignment = Alignment.CenterHorizontally) {
                Icon(painterResource(R.drawable.ic_transfers), null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
                Text(stringResource(R.string.nothing_here), color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            return@Scaffold
        }
        LazyColumn(Modifier.padding(padding).fillMaxSize().testTag("transfers")) {
            items(model.refused.size) { i -> Refused(model.refused[i]) { model.drop(it) } }
            items(model.transfers.size) { i ->
                val t = model.transfers[i]
                Transfer(t, maxOf(progress[t.id] ?: 0L, t.done), speed[t.id] ?: 0L, model)
            }
        }
    }
}

@OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
@Composable
private fun Transfer(t: TransferInfo, done: Long, perSecond: Long, model: TransfersModel) {
    val state = when (t.state) {
        TransferState.QUEUED -> if (t.error.isNotEmpty()) t.error else if (done > 0) stringResource(if (t.kind == TransferKind.UPLOAD) R.string.uploading else R.string.downloading) else stringResource(R.string.waiting)
        TransferState.DONE -> stringResource(R.string.done)
        TransferState.FAILED -> t.error.ifEmpty { stringResource(R.string.failed) }
        TransferState.CONFLICT -> stringResource(if (t.error == "changed") R.string.conflict_changed else R.string.conflict_exists)
        TransferState.CANCELLED -> ""
    }
    ListItem(
        headlineContent = { Text(t.name, maxLines = 1, overflow = TextOverflow.MiddleEllipsis) },
        supportingContent = {
            Column {
                Row(verticalAlignment = Alignment.Bottom) {
                    Text(
                        TransferText.line(state, done, t.size),
                        color = if (t.state == TransferState.CONFLICT || t.state == TransferState.FAILED) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.weight(1f),
                    )
                    // The speed, small and quiet at the end of the line.
                    val speed = if (t.state == TransferState.QUEUED && t.error.isEmpty()) TransferText.speed(perSecond) else null
                    if (speed != null) {
                        Text(speed, style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.outline, modifier = Modifier.padding(start = 8.dp))
                    }
                }
                if (t.state == TransferState.QUEUED && t.size > 0) {
                    LinearProgressIndicator(progress = { (done.toFloat() / t.size).coerceIn(0f, 1f) }, modifier = Modifier.fillMaxWidth().padding(top = 4.dp))
                }
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    when (t.state) {
                        TransferState.CONFLICT -> {
                            OutlinedButton(onClick = { model.resolve(t, Resolution.KEEP_BOTH) }, modifier = Modifier.testTag("keep-both")) { Text(stringResource(R.string.keep_both)) }
                            OutlinedButton(onClick = { model.resolve(t, Resolution.REPLACE) }, modifier = Modifier.testTag("replace")) { Text(stringResource(R.string.replace)) }
                            // One group of three choices, one emphasis.
                            OutlinedButton(onClick = { model.resolve(t, Resolution.DISCARD) }, modifier = Modifier.testTag("discard")) { Text(stringResource(R.string.discard)) }
                        }
                        TransferState.FAILED -> {
                            OutlinedButton(onClick = { model.retry(t) }, modifier = Modifier.testTag("retry")) { Text(stringResource(R.string.retry)) }
                            OutlinedButton(onClick = { model.cancel(t) }) { Text(stringResource(SharedR.string.cancel)) }
                        }
                        TransferState.QUEUED -> TextButton(onClick = { model.cancel(t) }, modifier = Modifier.testTag("cancel-transfer")) { Text(stringResource(SharedR.string.cancel)) }
                        else -> Unit
                    }
                }
            }
        },
        leadingContent = { Icon(painterResource(if (t.kind == TransferKind.UPLOAD) R.drawable.ic_upload else R.drawable.ic_download), null) },
        modifier = Modifier.testTag("transfer:${t.name}"),
    )
    HorizontalDivider()
}

@Composable
private fun Refused(p: PendingChange, onDrop: (PendingChange) -> Unit) {
    val name = p.path.substringAfterLast('/')
    val what = when (p.kind) {
        "mkdir" -> stringResource(R.string.change_mkdir, name)
        "move" -> stringResource(R.string.change_move, name)
        "delete" -> stringResource(R.string.change_delete, name)
        else -> stringResource(R.string.change_favourite, name)
    }
    ListItem(
        headlineContent = { Text(what, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        supportingContent = { Text(stringResource(R.string.not_sent) + " · " + p.error, color = MaterialTheme.colorScheme.error) },
        trailingContent = { TextButton(onClick = { onDrop(p) }, modifier = Modifier.testTag("drop")) { Text(stringResource(R.string.drop)) } },
        modifier = Modifier.testTag("refused:$name"),
    )
    HorizontalDivider()
}
