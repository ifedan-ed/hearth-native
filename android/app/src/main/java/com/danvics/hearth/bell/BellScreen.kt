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
import androidx.compose.material3.Badge
import androidx.compose.material3.BadgedBox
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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.core.AppNotification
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
 * unread ones marked; a tap opens what it is about (marked read), a swipe
 * marks it read, and Mark all read clears them. Label and control only.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun BellSheet(model: BellModel, onOpen: (String) -> Unit, onDismiss: () -> Unit) {
    val state by model.bell.collectAsState()
    LaunchedEffect(model) { model.load() }
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
        Column(Modifier.fillMaxWidth().testTag("bell-sheet")) {
            Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(R.string.notifications), style = MaterialTheme.typography.titleLarge, modifier = Modifier.weight(1f))
                TextButton(onClick = model::markAllRead, enabled = state.unread > 0, modifier = Modifier.testTag("bell-read-all")) {
                    Text(stringResource(R.string.mark_all_read))
                }
            }
            state.failure?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(16.dp)) }
            if (state.items.isEmpty() && state.failure == null) {
                Box(Modifier.fillMaxWidth().padding(32.dp), contentAlignment = Alignment.Center) {
                    Text(stringResource(R.string.no_notifications), color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
            }
            LazyColumn(Modifier.fillMaxWidth()) {
                items(state.items, key = { it.id }) { item ->
                    BellRow(item, onOpen = {
                        if (!item.read) model.markRead(item.id)
                        onOpen(item.link)
                    }, onRead = { model.markRead(item.id) })
                }
            }
        }
    }
}

/** One notification: a dot while unread, its line, when; swiped, it is marked read. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun BellRow(item: AppNotification, onOpen: () -> Unit, onRead: () -> Unit) {
    val swipe = rememberSwipeToDismissBoxState(confirmValueChange = { v ->
        if (v != SwipeToDismissBoxValue.Settled && !item.read) onRead()
        false
    })
    SwipeToDismissBox(
        swipe,
        backgroundContent = {
            Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.secondaryContainer).padding(horizontal = 24.dp),
                contentAlignment = Alignment.CenterEnd) {
                Text(stringResource(R.string.mark_read), color = MaterialTheme.colorScheme.onSecondaryContainer)
            }
        },
        enableDismissFromStartToEnd = false,
        enableDismissFromEndToStart = !item.read,
        modifier = Modifier.testTag("bell-item:${item.id}"),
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
