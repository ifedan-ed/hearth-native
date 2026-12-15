package com.danvics.hearth.library

import com.danvics.hearth.shared.R as SharedR
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Checkbox
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.FileEntry
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.LibraryBook
import com.danvics.hearth.core.LibraryShelf
import com.danvics.hearth.files.FilesModel
import com.danvics.hearth.files.FolderRows
import com.danvics.hearth.files.NameDialog
import com.danvics.hearth.files.WebKind
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** One row of a sheet: an icon and its label (the danger colour for [danger]). */
@Composable
private fun SheetRow(icon: Int, label: String, tag: String, danger: Boolean = false, onClick: () -> Unit) {
    val colour = if (danger) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurface
    Row(
        Modifier.fillMaxWidth().heightIn(min = 52.dp).clickable(onClick = onClick).padding(horizontal = 16.dp).testTag(tag),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(painterResource(icon), null, Modifier.size(22.dp), tint = if (danger) colour else MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.width(20.dp))
        Text(label, style = MaterialTheme.typography.bodyLarge, color = colour)
    }
}

/**
 * A file's menu as a bottom sheet (as Files' items): its cover and title,
 * then Shelves, Make available offline (or Remove download), Show in
 * Files, and Remove from Library last, in the danger colour.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun BookMenu(
    core: HearthInterface,
    b: LibraryBook,
    kept: Boolean,
    onDismiss: () -> Unit,
    onShelves: () -> Unit,
    onKeep: () -> Unit,
    onShowInFiles: () -> Unit,
    onForget: () -> Unit,
) {
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = sheet, containerColor = MaterialTheme.colorScheme.surfaceContainer) {
        Column(Modifier.navigationBarsPadding().padding(bottom = 8.dp).testTag("book-sheet")) {
            Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Cover(core, b, 40.dp)
                Spacer(Modifier.width(16.dp))
                Column {
                    Text(b.title, style = MaterialTheme.typography.titleMedium, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    if (b.author.isNotEmpty()) Text(b.author, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
            }
            HorizontalDivider(Modifier.padding(vertical = 4.dp), color = MaterialTheme.colorScheme.outlineVariant)
            val then = { act: () -> Unit -> { onDismiss(); act() } }
            SheetRow(R.drawable.ic_shelf, stringResource(R.string.shelves), "action:shelves", onClick = then(onShelves))
            if (kept) {
                SheetRow(R.drawable.ic_remove_download, stringResource(R.string.remove_offline), "action:unkeep", onClick = then(onKeep))
            } else {
                SheetRow(R.drawable.ic_make_offline, stringResource(R.string.keep_offline), "action:keep", onClick = then(onKeep))
            }
            SheetRow(R.drawable.ic_app_files, stringResource(R.string.show_in_files), "action:show-in-files", onClick = then(onShowInFiles))
            SheetRow(R.drawable.ic_delete, stringResource(R.string.remove_from_library), "action:forget", danger = true, onClick = then(onForget))
        }
    }
}

/** The shelves [b] is on, ticked; a tick shelves it at once. New shelf
 *  makes one and puts the file on it. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ShelvesForBook(model: LibraryModel, b: LibraryBook, onDismiss: () -> Unit) {
    var naming by remember { mutableStateOf(false) }
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = sheet, containerColor = MaterialTheme.colorScheme.surfaceContainer) {
        Column(Modifier.navigationBarsPadding().padding(bottom = 8.dp).verticalScroll(rememberScrollState()).testTag("shelves-sheet")) {
            Text(stringResource(R.string.shelves), style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp))
            for (s in model.shelves) {
                val on = s.id in b.shelves
                ListItem(
                    headlineContent = { Text(s.name) },
                    leadingContent = { Checkbox(checked = on, onCheckedChange = null) },
                    colors = ListItemDefaults.colors(containerColor = Color.Transparent),
                    modifier = Modifier.clickable { model.shelve(b, s.id, !on) }.testTag("shelve:${s.name}"),
                )
            }
            SheetRow(R.drawable.ic_add, stringResource(R.string.new_shelf), "shelf-new") { naming = true }
        }
    }
    if (naming) {
        NameDialog(R.string.new_shelf, R.string.create, "", onDone = { name ->
            naming = false
            model.addShelf(name) { s -> model.shelve(b, s.id, true) }
        }, onDismiss = { naming = false })
    }
}

/** The shelves to manage: each to rename or remove; a new one to make. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ManageShelves(model: LibraryModel, onDismiss: () -> Unit) {
    var naming by remember { mutableStateOf(false) }
    var renaming by remember { mutableStateOf<LibraryShelf?>(null) }
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = sheet, containerColor = MaterialTheme.colorScheme.surfaceContainer) {
        Column(Modifier.navigationBarsPadding().padding(bottom = 8.dp).verticalScroll(rememberScrollState()).testTag("manage-shelves")) {
            Text(stringResource(R.string.shelves), style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp))
            for (s in model.shelves) {
                ListItem(
                    headlineContent = { Text(s.name) },
                    supportingContent = { Text(s.files.toString()) },
                    leadingContent = { Icon(painterResource(R.drawable.ic_shelf), null) },
                    trailingContent = {
                        Row {
                            IconButton(onClick = { renaming = s }, modifier = Modifier.testTag("shelf-rename:${s.name}")) {
                                Icon(painterResource(R.drawable.ic_edit), stringResource(R.string.rename))
                            }
                            IconButton(onClick = { model.deleteShelf(s) }, modifier = Modifier.testTag("shelf-delete:${s.name}")) {
                                Icon(painterResource(R.drawable.ic_delete), stringResource(R.string.delete), tint = MaterialTheme.colorScheme.error)
                            }
                        }
                    },
                    colors = ListItemDefaults.colors(containerColor = Color.Transparent),
                    modifier = Modifier.testTag("managed:${s.name}"),
                )
            }
            SheetRow(R.drawable.ic_add, stringResource(R.string.new_shelf), "shelf-add") { naming = true }
        }
    }
    if (naming) {
        NameDialog(R.string.new_shelf, R.string.create, "", onDone = { naming = false; model.addShelf(it) }, onDismiss = { naming = false })
    }
    renaming?.let { s ->
        NameDialog(R.string.rename, R.string.save, s.name, onDone = { renaming = null; model.renameShelf(s, it) }, onDismiss = { renaming = null })
    }
}

/**
 * Add to Library, as the web adds: a book or a PDF picked from one's
 * files (folders to go into; only EPUBs and PDFs listed among the files),
 * then opened, which puts it on the shelf. The device's cache first,
 * Hearth's listing behind it.
 */
@Composable
fun BookPicker(core: HearthInterface, onPick: (FileEntry) -> Unit, onDismiss: () -> Unit) {
    val stack = remember { mutableStateListOf(FilesModel.ROOT) }
    val here = stack.last()
    var rows by remember { mutableStateOf(readable(core, here)) }
    LaunchedEffect(here) {
        rows = readable(core, here)
        try {
            withContext(Dispatchers.IO) { core.refreshFolder(here) }
        } catch (e: CoreException) {
            // Offline: the cache is what there is.
        }
        rows = readable(core, here)
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = {
            Column {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    if (stack.size > 1) {
                        IconButton(onClick = { stack.removeAt(stack.lastIndex) }, modifier = Modifier.testTag("picker-up")) {
                            Icon(painterResource(R.drawable.ic_arrow_back), stringResource(SharedR.string.back))
                        }
                    }
                    Text(if (here == FilesModel.ROOT) stringResource(R.string.add_to_library) else here.substringAfterLast('/'), maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                HorizontalDivider(Modifier.padding(top = 8.dp))
            }
        },
        text = {
            LazyColumn(Modifier.heightIn(max = 400.dp).testTag("book-picker")) {
                items(rows.size) { i ->
                    val f = rows[i]
                    ListItem(
                        headlineContent = { Text(f.name, maxLines = 2, overflow = TextOverflow.MiddleEllipsis) },
                        leadingContent = {
                            Icon(
                                painterResource(
                                    when {
                                        f.isDir -> R.drawable.ic_folder
                                        WebKind.of(f) == WebKind.Pdf -> R.drawable.ic_file_pdf
                                        else -> R.drawable.ic_app_library
                                    },
                                ),
                                null,
                            )
                        },
                        colors = ListItemDefaults.colors(containerColor = Color.Transparent),
                        modifier = Modifier.clickable { if (f.isDir) stack.add(f.path) else onPick(f) }.testTag("pick:${f.name}"),
                    )
                }
            }
        },
        confirmButton = {},
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(SharedR.string.cancel)) } },
    )
}

/** [dir]'s folders and its books and PDFs, from the cache. */
private fun readable(core: HearthInterface, dir: String): List<FileEntry> = try {
    val n = core.folderCount(dir)
    val out = ArrayList<FileEntry>()
    var offset = 0uL
    while (offset < n) {
        val page = core.folderPage(dir, FolderRows.BY_NAME, offset, 200u)
        if (page.isEmpty()) break
        out += page.filter { it.isDir || WebKind.of(it) == WebKind.Pdf || WebKind.of(it) == WebKind.Book }
        offset += page.size.toULong()
    }
    out
} catch (e: CoreException) {
    emptyList()
}
