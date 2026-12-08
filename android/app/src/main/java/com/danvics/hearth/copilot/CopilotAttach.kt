package com.danvics.hearth.copilot

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.FileEntry
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.files.FolderRows
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import com.danvics.hearth.shared.R as SharedR

/**
 * A file of Files, chosen by going through the folders (the device's copy
 * at once, Hearth's listing behind): what is attached, or a project's
 * file. A tap on a file picks it ([onPick] gets it).
 */
@Composable
fun AttachPicker(core: HearthInterface, onPick: (FileEntry) -> Unit, onDismiss: () -> Unit) {
    val stack = remember { mutableStateListOf("/") }
    val here = stack.last()
    var rows by remember { mutableStateOf(entries(core, here)) }
    LaunchedEffect(here) {
        rows = entries(core, here)
        try {
            withContext(Dispatchers.Default) { core.refreshFolder(here) }
        } catch (e: CoreException) {
            // Offline: the device's copy is what there is.
        }
        rows = entries(core, here)
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = {
            Column {
                ListItem(
                    headlineContent = { Text(if (here == "/") stringResource(R.string.my_files) else here.substringAfterLast('/'), maxLines = 1, overflow = TextOverflow.Ellipsis) },
                    leadingContent = {
                        if (stack.size > 1) {
                            IconButton(onClick = { stack.removeAt(stack.lastIndex) }) {
                                Icon(painterResource(R.drawable.ic_arrow_back), stringResource(SharedR.string.back))
                            }
                        }
                    },
                )
                HorizontalDivider()
            }
        },
        text = {
            LazyColumn(Modifier.heightIn(max = 380.dp).testTag("copilot-attach-picker")) {
                items(rows, key = { it.path }) { f ->
                    ListItem(
                        headlineContent = { Text(f.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                        leadingContent = { Icon(painterResource(if (f.isDir) R.drawable.ic_folder else R.drawable.ic_file), null) },
                        modifier = Modifier.clickable {
                            if (f.isDir) stack.add(f.path) else onPick(f)
                        }.testTag("attach:${f.name}"),
                    )
                }
            }
        },
        confirmButton = {},
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(SharedR.string.cancel)) } },
    )
}

/** The folder's rows on the device, folders first, by name. */
private fun entries(core: HearthInterface, dir: String): List<FileEntry> = try {
    core.folderPage(dir, FolderRows.BY_NAME, 0uL, 500u)
} catch (e: CoreException) {
    emptyList()
}
