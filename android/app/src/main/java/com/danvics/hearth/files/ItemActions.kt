package com.danvics.hearth.files

import com.danvics.hearth.shared.R as SharedR
import androidx.compose.foundation.clickable
import androidx.compose.foundation.verticalScroll
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.Alignment
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.OutlinedTextField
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
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.core.FileEntry
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.OnDevice

/** The things one can do to an item, offered as its rights allow. */
enum class Action(val label: Int, val tag: String) {
    Open(R.string.open, "open"),
    /** A PDF into the Library, and opened (library/Reading.kt). */
    Read(R.string.read, "read"),
    Details(R.string.details, "details"),
    Send(R.string.send_copy, "send"),
    Sharing(R.string.sharing, "sharing"),
    Favourite(R.string.add_favourite, "favourite"),
    Unfavourite(R.string.remove_favourite, "unfavourite"),
    Keep(R.string.keep_offline, "keep"),
    Unkeep(R.string.remove_offline, "unkeep"),
    Download(R.string.download, "download"),
    Rename(R.string.rename, "rename"),
    Move(R.string.move, "move"),

    /** A copy made on Hearth, in a folder picked as Move's is. */
    Copy(R.string.copy, "copy"),
    Delete(R.string.delete, "delete"),
    ;

    companion object {
        /** What [e] offers: rights 2 update, 8 delete, 16 share; an item
         *  not in one's files (a share not added) offers nothing here. */
        fun of(e: FileEntry): List<Action> = if (e.path.isEmpty()) emptyList() else buildList {
            if (!e.isDir) {
                add(Open)
                if (WebKind.of(e) == WebKind.Pdf) add(Read)
                add(Details)
                add(Send)
            }
            if (e.perms and 16L != 0L) add(Sharing)
            add(if (e.favourite) Unfavourite else Favourite)
            // Kept, or on its way: either is undone by Remove download.
            add(if (e.onDevice == OnDevice.KEPT || e.onDevice == OnDevice.FETCHING) Unkeep else Keep)
            if (!e.isDir) add(Download)
            // Copying only reads the item; the folder picked says whether
            // one may add to it.
            add(Copy)
            if (e.perms and 8L != 0L) {
                add(Rename)
                add(Move)
                add(Delete)
            }
        }
    }
}

/**
 * An item's actions as a bottom sheet (docs/design.md, "Sheets"): the
 * item's picture and name at the top, then one row per action; Delete in
 * the danger colour, last. A sheet rather than a menu by the row: big
 * targets at the thumb, as OneDrive and Dropbox offer them.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ItemMenu(core: HearthInterface, e: FileEntry, open: Boolean, onDismiss: () -> Unit, onAction: (Action) -> Unit) {
    if (!open) return
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = sheet, containerColor = MaterialTheme.colorScheme.surfaceContainer) {
        // The rows scroll: a file with every action (a PDF: Read, Copy and
        // the rest) is taller than a phone at the larger text sizes, and
        // the last rows (Move, Delete) were then out of reach.
        Column(
            Modifier.navigationBarsPadding().padding(bottom = 8.dp)
                .verticalScroll(androidx.compose.foundation.rememberScrollState()).testTag("item-sheet"),
        ) {
            Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Picture(core, e)
                Spacer(Modifier.width(16.dp))
                Text(e.name, style = MaterialTheme.typography.titleMedium, maxLines = 2, overflow = TextOverflow.MiddleEllipsis)
            }
            HorizontalDivider(Modifier.padding(vertical = 4.dp), color = MaterialTheme.colorScheme.outlineVariant)
            // Read only where the shell offers it (an account with the Library).
            val reading = com.danvics.hearth.library.LocalReading.current
            for (a in Action.of(e).filter { it != Action.Read || reading != null }) {
                val danger = a == Action.Delete
                val colour = if (danger) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurface
                Row(
                    Modifier
                        .fillMaxWidth()
                        .heightIn(min = 52.dp)
                        .clickable { onDismiss(); onAction(a) }
                        .padding(horizontal = 16.dp)
                        .testTag("action:${a.tag}"),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    CompositionLocalProvider(LocalContentColor provides if (danger) colour else MaterialTheme.colorScheme.onSurfaceVariant) { ActionIcon(a) }
                    Spacer(Modifier.width(20.dp))
                    Text(stringResource(a.label), style = MaterialTheme.typography.bodyLarge, color = colour)
                }
            }
        }
    }
}

@Composable
fun ActionIcon(a: Action) {
    val icon = when (a) {
        Action.Open -> R.drawable.ic_file
        Action.Read -> R.drawable.ic_app_library
        Action.Details -> R.drawable.ic_info
        Action.Send -> R.drawable.ic_share
        Action.Sharing -> R.drawable.ic_people
        Action.Favourite -> R.drawable.ic_star_outline
        Action.Unfavourite -> R.drawable.ic_star
        Action.Keep -> R.drawable.ic_make_offline
        Action.Unkeep -> R.drawable.ic_remove_download
        Action.Download -> R.drawable.ic_download
        Action.Rename -> R.drawable.ic_edit
        Action.Move -> R.drawable.ic_app_files
        Action.Copy -> R.drawable.ic_copy
        Action.Delete -> R.drawable.ic_delete
    }
    Icon(painterResource(icon), null, Modifier.size(22.dp))
}

/** Select once on opening. Files can leave an editable extension
 *  outside the selection. Other names are selected in full. [above]: a
 *  choice that goes with the name, over its field. */
@Composable
fun NameDialog(title: Int, confirm: Int, initial: String, selectionEnd: Int = initial.length, onDone: (String) -> Unit, onDismiss: () -> Unit, above: (@Composable () -> Unit)? = null) {
    var value by remember(initial, selectionEnd) { mutableStateOf(TextFieldValue(initial, TextRange(0, selectionEnd))) }
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    val ok = value.text.isNotBlank() && !value.text.contains('/') && value.text != initial
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(title)) },
        text = {
            Column {
                above?.invoke()
                OutlinedTextField(
                    value, { value = it }, singleLine = true, label = { Text(stringResource(R.string.name)) },
                    modifier = Modifier.fillMaxWidth().focusRequester(focus).testTag("name-field"),
                )
            }
        },
        confirmButton = { TextButton(onClick = { onDone(value.text.trim()) }, enabled = ok, modifier = Modifier.testTag("name-ok")) { Text(stringResource(confirm)) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(SharedR.string.cancel)) } },
    )
}

/** Deleting asks once (it goes to Hearth's trash). */
@Composable
fun DeleteDialog(e: FileEntry, onDone: () -> Unit, onDismiss: () -> Unit) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.delete_confirm, e.name)) },
        confirmButton = { TextButton(onClick = onDone, modifier = Modifier.testTag("delete-ok")) { Text(stringResource(R.string.delete)) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(SharedR.string.cancel)) } },
    )
}

/**
 * A folder to pick (a move's or a copy's destination, the share sheet's
 * upload place): one's folders from the device's cache, listed again from
 * Hearth on the way down. [exclude] (the folder being moved or copied)
 * cannot be entered. It opens at [start] (where the item is, unless
 * given); [itsOwnFolder] lets the folder the item is in be picked (a copy
 * beside its original; a move there would move nothing).
 */
@Composable
fun FolderPicker(
    core: HearthInterface, title: Int, confirm: Int, exclude: String?, onPick: (String) -> Unit, onDismiss: () -> Unit,
    start: String = exclude?.let(FilesModel::parentOf) ?: "/", itsOwnFolder: Boolean = false,
) {
    // It opens where the item is (a move is most often near by), with the
    // way up through the folders above.
    val stack = remember { mutableStateListOf(*FilesModel.ancestors(start).toTypedArray()) }
    val here = stack.last()
    var rows by remember { mutableStateOf(folders(core, here)) }
    LaunchedEffect(here) {
        rows = folders(core, here)
        try {
            kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.Default) { core.refreshFolder(here) }
        } catch (e: com.danvics.hearth.core.CoreException) {
            // Offline: the cache is what there is.
        }
        rows = folders(core, here)
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = {
            Column {
                Text(stringResource(title))
                Box(Modifier.fillMaxWidth()) {
                    ListItem(
                        headlineContent = { Text(if (here == "/") stringResource(R.string.my_files) else here.substringAfterLast('/')) },
                        leadingContent = {
                            if (stack.size > 1) {
                                IconButton(onClick = { stack.removeAt(stack.lastIndex) }, modifier = Modifier.testTag("picker-up")) {
                                    Icon(painterResource(R.drawable.ic_arrow_back), stringResource(SharedR.string.back))
                                }
                            }
                        },
                    )
                }
                HorizontalDivider()
            }
        },
        text = {
            LazyColumn(Modifier.heightIn(max = 360.dp).testTag("folder-picker")) {
                items(rows.size) { i ->
                    val f = rows[i]
                    val blocked = exclude != null && (f.path == exclude || f.path.startsWith("$exclude/"))
                    ListItem(
                        headlineContent = { Text(f.name) },
                        leadingContent = { Icon(painterResource(R.drawable.ic_folder), null) },
                        modifier = Modifier.clickable(enabled = !blocked) { stack.add(f.path) }.testTag("pick:${f.name}"),
                    )
                }
            }
        },
        confirmButton = {
            val parentOfExcluded = exclude?.let { FilesModel.parentOf(it) }
            TextButton(onClick = { onPick(here) }, enabled = itsOwnFolder || here != parentOfExcluded, modifier = Modifier.testTag("picker-ok")) {
                Text(stringResource(confirm))
            }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(SharedR.string.cancel)) } },
    )
}

/** The folders of [dir] in the cache. */
internal fun folders(core: HearthInterface, dir: String): List<FileEntry> = try {
    val n = core.folderCount(dir)
    // Folders come first: read until the first file.
    val out = ArrayList<FileEntry>()
    var offset = 0uL
    while (offset < n) {
        val page = core.folderPage(dir, FolderRows.BY_NAME, offset, 200u)
        val dirs = page.takeWhile { it.isDir }
        out += dirs
        if (dirs.size < page.size) break
        offset += 200u
    }
    out
} catch (e: com.danvics.hearth.core.CoreException) {
    emptyList()
}
