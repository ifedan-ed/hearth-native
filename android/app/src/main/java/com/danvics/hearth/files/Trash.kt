package com.danvics.hearth.files

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.core.TrashEntry
import com.danvics.hearth.notes.ActionSheet
import com.danvics.hearth.notes.SheetRow
import com.danvics.hearth.shared.R as SharedR
import com.danvics.hearth.ui.EmptyState
import com.danvics.hearth.ui.Gutter

/**
 * The Trash place: what was deleted, as Hearth lists it (newest first),
 * each with the folder it was in and when it went. A tap (or its menu)
 * offers Restore, which puts it back where it was, and Delete forever,
 * asked once. Nothing of the trash is kept on the device: with no network
 * the list is as it was last read, and a change says Hearth is not
 * reachable.
 */
@Composable
fun TrashContent(model: FilesModel) {
    val trashed = model.trash
    var acting by remember { mutableStateOf<TrashEntry?>(null) }
    var deleting by remember { mutableStateOf<TrashEntry?>(null) }
    when {
        // Not read yet: the pull indicator above shows the reading.
        trashed == null -> Box(Modifier.fillMaxSize().verticalScroll(rememberScrollState()))
        // Scrolls, so the pull that reads the trash again has something to pull.
        trashed.isEmpty() -> Box(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).testTag("trash-none")) {
            EmptyState(R.drawable.ic_delete, stringResource(R.string.nothing_here))
        }
        else -> LazyColumn(Modifier.fillMaxSize().testTag("trash-list"), contentPadding = PaddingValues(bottom = 88.dp)) {
            items(trashed, key = { it.id }) { t ->
                ListItem(
                    headlineContent = { Text(t.name, maxLines = 1, overflow = TextOverflow.MiddleEllipsis) },
                    supportingContent = {
                        val folder = FilesModel.parentOf(t.originalPath)
                        val from = if (folder == FilesModel.ROOT) stringResource(R.string.my_files) else folder.substringAfterLast('/')
                        Text(stringResource(R.string.deleted_from, from) + " · " + EntryText.date(t.deletedMs), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    },
                    leadingContent = {
                        Icon(
                            painterResource(if (t.isDir) R.drawable.ic_folder else R.drawable.ic_file), null,
                            tint = if (t.isDir) com.danvics.hearth.ui.hearthColours.folder else MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    },
                    trailingContent = {
                        IconButton(onClick = { acting = t }, modifier = Modifier.testTag("trash-menu:${t.name}")) {
                            Icon(painterResource(R.drawable.ic_more), stringResource(R.string.more))
                        }
                    },
                    colors = ListItemDefaults.colors(containerColor = Color.Transparent),
                    modifier = Modifier.clickable { acting = t }.testTag("trash:${t.name}"),
                )
            }
        }
    }
    acting?.let { t ->
        ActionSheet("trash-sheet", onDismiss = { acting = null }, head = {
            Column(Modifier.fillMaxWidth().padding(horizontal = Gutter, vertical = 8.dp)) {
                Text(t.name, style = MaterialTheme.typography.titleMedium, maxLines = 2, overflow = TextOverflow.MiddleEllipsis)
            }
        }) {
            SheetRow(R.drawable.ic_undo, stringResource(R.string.restore), "trash-restore") { acting = null; model.restore(t) }
            SheetRow(R.drawable.ic_delete, stringResource(R.string.delete_forever), "trash-delete", MaterialTheme.colorScheme.error) { acting = null; deleting = t }
        }
    }
    deleting?.let { t ->
        AlertDialog(
            onDismissRequest = { deleting = null },
            title = { Text(stringResource(R.string.delete_forever_confirm, t.name)) },
            confirmButton = {
                TextButton(onClick = { deleting = null; model.deleteForever(t) }, modifier = Modifier.testTag("trash-delete-ok")) {
                    Text(stringResource(R.string.delete_forever), color = MaterialTheme.colorScheme.error)
                }
            },
            dismissButton = { TextButton(onClick = { deleting = null }) { Text(stringResource(SharedR.string.cancel)) } },
        )
    }
}

/** Trash's bar action: Empty trash (while there is something in it),
 *  asked once. */
@Composable
fun TrashEmptyButton(model: FilesModel) {
    if (model.trash.isNullOrEmpty()) return
    var asking by remember { mutableStateOf(false) }
    IconButton(onClick = { asking = true }, modifier = Modifier.testTag("trash-empty")) {
        Icon(painterResource(R.drawable.ic_delete), stringResource(R.string.empty_trash))
    }
    if (asking) {
        AlertDialog(
            onDismissRequest = { asking = false },
            title = { Text(stringResource(R.string.empty_trash_confirm)) },
            confirmButton = {
                TextButton(onClick = { asking = false; model.emptyTrash() }, modifier = Modifier.testTag("trash-empty-ok")) {
                    Text(stringResource(R.string.empty_trash), color = MaterialTheme.colorScheme.error)
                }
            },
            dismissButton = { TextButton(onClick = { asking = false }) { Text(stringResource(SharedR.string.cancel)) } },
        )
    }
}
