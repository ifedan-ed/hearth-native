package com.danvics.hearth.bell

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Badge
import androidx.compose.material3.BadgedBox
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.SwipeToDismissBox
import androidx.compose.material3.SwipeToDismissBoxValue
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.material3.rememberSwipeToDismissBoxState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.core.AppNotification
import com.danvics.hearth.shared.R as SharedR
import com.danvics.hearth.ui.tagsAsIds
import java.time.Instant
import java.time.format.DateTimeFormatter
import java.time.ZoneId
import java.time.format.FormatStyle

/** The bar's bell: the unread count as its mark; a tap shows the list. */
@Composable
fun BellButton(model: BellModel, onClick: () -> Unit) {
    val state by model.bell.collectAsState()
    IconButton(onClick = onClick, modifier = Modifier.testTag("bell")) {
        BadgedBox(badge = { if (state.unread > 0) Badge { Text(state.unread.toString()) } }) {
            Icon(painterResource(R.drawable.ic_notifications), stringResource(R.string.notifications))
        }
    }
}

/**
 * Hearth's notifications, as the web's bell lists them: newest first, the
 * unread ones marked. A tap opens what it is about (marked read); a row
 * swiped towards the start is deleted, towards the end marked read; the
 * menu marks all read or clears all (asked once). The list is the
 * device's, which the core keeps as Hearth has it, so one deleted on the
 * web leaves here by itself. Label and control only.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun BellSheet(model: BellModel, onOpen: (String) -> Unit, onDismiss: () -> Unit) {
    val state by model.bell.collectAsState()
    // Opened: what is waiting is sent and Hearth's list read now.
    LaunchedEffect(model) { model.refresh() }
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
        // The sheet is a window of its own: its tags are ids there too
        // (the flows that drive the app from outside find rows by them).
        Column(Modifier.fillMaxWidth().tagsAsIds().testTag("bell-sheet")) {
            Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(R.string.notifications), style = MaterialTheme.typography.titleLarge, modifier = Modifier.weight(1f))
                BellMenu(state, model)
            }
            state.failure?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(16.dp)) }
            if (state.items.isEmpty() && state.failure == null) {
                Box(Modifier.fillMaxWidth().padding(32.dp).testTag("bell-empty"), contentAlignment = Alignment.Center) {
                    Text(stringResource(R.string.no_notifications), color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
            }
            LazyColumn(Modifier.fillMaxWidth()) {
                items(state.items, key = { it.id }) { item ->
                    BellRow(
                        item,
                        onOpen = {
                            if (!item.read) model.markRead(item.id)
                            onOpen(item.link)
                        },
                        onRead = { model.markRead(item.id) },
                        onDelete = { model.delete(item.id) },
                        modifier = Modifier.animateItem(),
                    )
                }
            }
        }
    }
}

/** What acts on the whole list: Mark all read, and Clear all after its one question. */
@Composable
private fun BellMenu(state: BellState, model: BellModel) {
    var open by remember { mutableStateOf(false) }
    var clearing by remember { mutableStateOf(false) }
    Box {
        IconButton(onClick = { open = true }, modifier = Modifier.testTag("bell-more")) {
            Icon(painterResource(R.drawable.ic_more), stringResource(R.string.more))
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            DropdownMenuItem(
                text = { Text(stringResource(R.string.mark_all_read)) },
                onClick = { open = false; model.markAllRead() },
                enabled = state.unread > 0,
                modifier = Modifier.testTag("bell-read-all"),
            )
            DropdownMenuItem(
                text = { Text(stringResource(R.string.clear_all)) },
                onClick = { open = false; clearing = true },
                enabled = state.items.isNotEmpty(),
                modifier = Modifier.testTag("bell-clear-all"),
            )
        }
    }
    if (clearing) {
        AlertDialog(
            onDismissRequest = { clearing = false },
            title = { Text(stringResource(R.string.clear_all_confirm)) },
            confirmButton = {
                TextButton(onClick = { clearing = false; model.clearAll() }, modifier = Modifier.testTag("bell-clear-ok")) {
                    Text(stringResource(R.string.clear_all), color = MaterialTheme.colorScheme.error)
                }
            },
            dismissButton = { TextButton(onClick = { clearing = false }) { Text(stringResource(SharedR.string.cancel)) } },
        )
    }
}

/**
 * One notification: a dot while unread, its line, when. Swiped towards
 * the start it is deleted (the row goes with the swipe); towards the end
 * it is marked read and springs back.
 */
@Composable
private fun BellRow(item: AppNotification, onOpen: () -> Unit, onRead: () -> Unit, onDelete: () -> Unit, modifier: Modifier = Modifier) {
    val swipe = rememberSwipeToDismissBoxState()
    // The row's actions as they are now (the effect below outlives this
    // composition).
    val read by rememberUpdatedState(onRead)
    val delete by rememberUpdatedState(onDelete)
    // Once per swipe that went past the threshold (keyed on where it
    // settled, as Files' rows: the box's own onDismiss runs again on every
    // recomposition while the row is swiped away). A deleted row leaves
    // with the list; a read one comes back in place, its dot gone.
    LaunchedEffect(swipe.settledValue) {
        when (swipe.settledValue) {
            SwipeToDismissBoxValue.EndToStart -> delete()
            SwipeToDismissBoxValue.StartToEnd -> {
                read()
                swipe.snapTo(SwipeToDismissBoxValue.Settled)
            }
            SwipeToDismissBoxValue.Settled -> Unit
        }
    }
    SwipeToDismissBox(
        swipe,
        backgroundContent = {
            // What the swipe under the finger will do, on the side it uncovers.
            val deleting = swipe.dismissDirection == SwipeToDismissBoxValue.EndToStart
            Box(
                Modifier.fillMaxSize()
                    .background(if (deleting) MaterialTheme.colorScheme.errorContainer else MaterialTheme.colorScheme.secondaryContainer)
                    .padding(horizontal = 24.dp),
                contentAlignment = if (deleting) Alignment.CenterEnd else Alignment.CenterStart,
            ) {
                // Material's swipe pattern: the action's icon beside its word.
                val tint = if (deleting) MaterialTheme.colorScheme.onErrorContainer else MaterialTheme.colorScheme.onSecondaryContainer
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Icon(painterResource(if (deleting) R.drawable.ic_delete else R.drawable.ic_check), null, tint = tint)
                    Text(stringResource(if (deleting) R.string.delete else R.string.mark_read), color = tint, style = MaterialTheme.typography.labelLarge)
                }
            }
        },
        enableDismissFromStartToEnd = !item.read,
        enableDismissFromEndToStart = true,
        modifier = modifier.testTag("bell-item:${item.id}"),
    ) {
        Row(
            Modifier.fillMaxWidth().background(MaterialTheme.colorScheme.surfaceContainerLow).clickable(onClick = onOpen)
                // The row is what a test finds (its children merge into it).
                .testTag(if (item.read) "bell-read:${item.id}" else "bell-unread:${item.id}")
                .padding(horizontal = 16.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Box(Modifier.size(8.dp).background(if (item.read) MaterialTheme.colorScheme.surfaceContainerLow else MaterialTheme.colorScheme.primary, CircleShape))
            Column(Modifier.weight(1f)) {
                Text(item.subject, fontWeight = if (item.read) FontWeight.Normal else FontWeight.SemiBold)
                `when`(item.createdAt)?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant) }
            }
        }
    }
    Spacer(Modifier.size(1.dp))
}

/** Hearth's RFC 3339 time as the phone's short date and time; null if unreadable. */
private fun `when`(text: String): String? = runCatching {
    DateTimeFormatter.ofLocalizedDateTime(FormatStyle.SHORT).withZone(ZoneId.systemDefault()).format(Instant.parse(text))
}.getOrNull()
