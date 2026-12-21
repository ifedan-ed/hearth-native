@file:OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)

package com.danvics.hearth.copilot

import android.content.ClipData
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.ClipEntry
import androidx.compose.ui.platform.LocalClipboard
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.app.Timings
import com.danvics.hearth.core.CopilotChat
import com.danvics.hearth.core.CopilotFolder
import com.danvics.hearth.core.CopilotFound
import com.danvics.hearth.core.CopilotProjectFile
import com.danvics.hearth.core.FileEntry
import com.danvics.hearth.ui.HearthTopBar
import com.danvics.hearth.ui.hearthColours
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import com.danvics.hearth.shared.R as SharedR

/**
 * The chats' history, as the web's (History.tsx): Search chats (the
 * person's own questions and answers, the match marked), Pinned, the
 * folders (each opens to its chats; its menu: New chat, Project, Rename,
 * Delete folder), the other chats, and the Archive. A chat's menu:
 * Rename, Pin, Move to folder, Archive, Share link or Copy link, Stop
 * sharing, Delete (with Undo).
 */
@Composable
internal fun ChatList(
    model: CopilotModel,
    onBack: (() -> Unit)?,
    onOpen: (Long) -> Unit,
    pickFile: (onPick: (FileEntry) -> Unit) -> Unit,
) {
    var words by rememberSaveable { mutableStateOf("") }
    var archive by rememberSaveable { mutableStateOf(false) }
    var found by remember { mutableStateOf<List<CopilotFound>?>(null) }
    var naming by remember { mutableStateOf<Naming?>(null) }
    var project by remember { mutableStateOf<CopilotFolder?>(null) }
    val open = remember { mutableStateListOf<Long>() }
    // Asked again when the chats change (one archived, unarchived or
    // deleted from this very list).
    LaunchedEffect(words, archive, model.listed) {
        val w = words.trim()
        if (w.isEmpty() && !archive) {
            found = null
            return@LaunchedEffect
        }
        // A pause while typing: one search for the words as they stand.
        delay(250)
        found = model.search(w, archive)
    }
    // The system's Back in the Archive goes to the chats, as the bar's does.
    androidx.activity.compose.BackHandler(enabled = archive) { archive = false }
    Column(Modifier.fillMaxSize().statusBarsPadding()) {
        HearthTopBar(
            stringResource(if (archive) R.string.copilot_archive else R.string.copilot_chats),
            onBack = if (archive) ({ archive = false }) else onBack,
        ) {
            IconButton(onClick = { naming = Naming.NewFolder }, modifier = Modifier.testTag("copilot-folder-new")) {
                Icon(painterResource(R.drawable.ic_folder_plus), stringResource(R.string.copilot_new_folder))
            }
            IconButton(onClick = { model.newChat(); onOpen(0) }, modifier = Modifier.testTag("copilot-new")) {
                Icon(painterResource(R.drawable.ic_compose), stringResource(R.string.copilot_new_chat))
            }
        }
        if (model.historyOffline) CopilotOffline("copilot-retry-history", model::refresh)
        OutlinedTextField(
            words, { words = it },
            placeholder = { Text(stringResource(R.string.copilot_search)) },
            leadingIcon = { Icon(painterResource(R.drawable.ic_search), null) },
            singleLine = true,
            modifier = Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 4.dp).testTag("copilot-search"),
        )
        LazyColumn(Modifier.fillMaxSize().testTag("copilot-chats").drawWithContent { drawContent(); Timings.end(CopilotModel.LIST_SPAN) }) {
            val f = found
            if (f != null) {
                caption(if (archive) R.string.copilot_archive else R.string.copilot_found)
                if (f.none { it.chat.id !in model.hidden }) {
                    item { Muted(if (archive) R.string.copilot_nothing_archived else R.string.copilot_no_match) }
                }
                items(f.filter { it.chat.id !in model.hidden }, key = { "f${it.chat.id}" }) { c ->
                    ChatRow(model, c.chat, archive, c.snippet, onOpen, onRename = { naming = Naming.Chat(c.chat) })
                }
            } else {
                if (model.pinned.isNotEmpty()) {
                    caption(R.string.copilot_pinned)
                    items(model.pinned, key = { "p${it.id}" }) { c ->
                        ChatRow(model, c, false, "", onOpen, onRename = { naming = Naming.Chat(c) })
                    }
                }
                if (model.folders.isNotEmpty()) caption(R.string.copilot_folders)
                model.folders.forEach { folder ->
                    item(key = "folder${folder.id}") {
                        FolderRow(model, folder, open.contains(folder.id), onToggle = {
                            if (!open.remove(folder.id)) open.add(folder.id)
                        }, onNew = { model.newChat(folder.id); onOpen(0) }, onProject = { project = folder },
                            onRename = { naming = Naming.Folder(folder) })
                    }
                    if (open.contains(folder.id)) {
                        val inside = model.chatsIn(folder.id)
                        if (inside.isEmpty()) item(key = "empty${folder.id}") { Muted(R.string.copilot_empty) }
                        items(inside, key = { "in${folder.id}-${it.id}" }) { c ->
                            Box(Modifier.padding(start = 24.dp)) {
                                ChatRow(model, c, false, "", onOpen, onRename = { naming = Naming.Chat(c) })
                            }
                        }
                    }
                }
                caption(R.string.copilot_chats)
                if (model.chats.isEmpty()) item { Muted(R.string.copilot_no_chats) }
                items(model.loose, key = { it.id }) { c ->
                    ChatRow(model, c, false, "", onOpen, onRename = { naming = Naming.Chat(c) })
                }
                item(key = "archive") {
                    ListItem(
                        headlineContent = { Text(stringResource(R.string.copilot_archive)) },
                        leadingContent = { Icon(painterResource(R.drawable.ic_archive), null) },
                        modifier = Modifier.clickable { archive = true }.testTag("copilot-archive"),
                    )
                }
            }
        }
    }
    naming?.let { n ->
        NameDialog(
            title = when (n) {
                is Naming.Chat -> R.string.copilot_rename_chat
                is Naming.Folder -> R.string.copilot_rename_folder
                Naming.NewFolder -> R.string.copilot_new_folder
            },
            initial = when (n) {
                is Naming.Chat -> n.chat.title
                is Naming.Folder -> n.folder.name
                Naming.NewFolder -> ""
            },
            onDismiss = { naming = null },
        ) { name ->
            when (n) {
                is Naming.Chat -> model.rename(n.chat.id, name)
                is Naming.Folder -> model.renameFolder(n.folder.id, name)
                Naming.NewFolder -> model.addFolder(name)
            }
            naming = null
        }
    }
    project?.let { f -> ProjectDialog(model, f, pickFile, onDismiss = { project = null }) }
}

/** What a name is being asked for. */
private sealed interface Naming {
    data class Chat(val chat: CopilotChat) : Naming
    data class Folder(val folder: CopilotFolder) : Naming
    data object NewFolder : Naming
}

private fun LazyListScope.caption(words: Int) {
    item(key = "caption$words") {
        Text(
            stringResource(words), style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.primary,
            modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
        )
    }
}

@Composable
private fun Muted(words: Int) {
    Text(stringResource(words), color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(16.dp))
}

/** A chat's row with its menu. */
@Composable
private fun ChatRow(
    model: CopilotModel,
    c: CopilotChat,
    archived: Boolean,
    snippet: String,
    onOpen: (Long) -> Unit,
    onRename: () -> Unit,
) {
    var menu by remember { mutableStateOf(false) }
    var moving by remember { mutableStateOf(false) }
    val clipboard = LocalClipboard.current
    val scope = rememberCoroutineScope()
    val copy: (String) -> Unit = { l -> scope.launch { clipboard.setClipEntry(ClipEntry(ClipData.newPlainText("", l))) } }
    ListItem(
        headlineContent = { Text(c.title.ifEmpty { stringResource(R.string.copilot_new_chat) }, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        supportingContent = if (snippet.isNotEmpty()) ({ Text(marked(snippet), maxLines = 2, overflow = TextOverflow.Ellipsis) }) else null,
        leadingContent = when {
            c.pinned -> ({ Icon(painterResource(R.drawable.ic_pin), null, Modifier.size(18.dp)) })
            c.share.isNotEmpty() -> ({ Icon(painterResource(R.drawable.ic_link), null, Modifier.size(18.dp)) })
            else -> null
        },
        trailingContent = {
            Box {
                IconButton(onClick = { menu = true }, modifier = Modifier.testTag("copilot-chat-menu:${c.title}")) {
                    Icon(painterResource(R.drawable.ic_more), stringResource(R.string.copilot_actions, c.title), Modifier.size(20.dp))
                }
                DropdownMenu(menu, onDismissRequest = { menu = false }) {
                    menuItem(R.string.rename, R.drawable.ic_edit, "copilot-chat-rename") { menu = false; onRename() }
                    if (!archived) {
                        menuItem(if (c.pinned) R.string.copilot_unpin else R.string.copilot_pin, if (c.pinned) R.drawable.ic_pin_off else R.drawable.ic_pin, "copilot-chat-pin") {
                            menu = false; model.pin(c.id, !c.pinned)
                        }
                        menuItem(R.string.copilot_move, R.drawable.ic_folder_move, "copilot-chat-move") { menu = false; moving = true }
                    }
                    menuItem(if (archived) R.string.copilot_unarchive else R.string.copilot_archive, if (archived) R.drawable.ic_unarchive else R.drawable.ic_archive, "copilot-chat-archive") {
                        menu = false; model.archive(c.id, !archived)
                    }
                    HorizontalDivider()
                    menuItem(if (c.share.isEmpty()) R.string.copilot_share_link else R.string.copilot_copy_link, if (c.share.isEmpty()) R.drawable.ic_share else R.drawable.ic_link, "copilot-chat-share") {
                        menu = false; model.share(c, copy)
                    }
                    if (c.share.isNotEmpty()) {
                        menuItem(R.string.copilot_stop_sharing, R.drawable.ic_close, "copilot-chat-unshare") { menu = false; model.stopSharing(c.id) }
                    }
                    HorizontalDivider()
                    menuItem(R.string.delete, R.drawable.ic_delete, "copilot-chat-delete") { menu = false; model.delete(c.id) }
                }
                DropdownMenu(moving, onDismissRequest = { moving = false }) {
                    DropdownMenuItem(text = { Text(stringResource(R.string.copilot_no_folder)) }, onClick = { moving = false; model.move(c.id, 0L) })
                    model.folders.forEach { f ->
                        DropdownMenuItem(text = { Text(f.name) }, onClick = { moving = false; model.move(c.id, f.id) },
                            modifier = Modifier.testTag("copilot-move-to:${f.name}"))
                    }
                }
            }
        },
        colors = ListItemDefaults.colors(containerColor = if (model.chat == c.id) hearthColours.fillStrong else Color.Transparent),
        modifier = Modifier.clickable { onOpen(c.id) }.testTag("copilot-chat:${c.title}"),
    )
}

@Composable
private fun menuItem(words: Int, icon: Int, tag: String, onClick: () -> Unit) {
    DropdownMenuItem(
        text = { Text(stringResource(words)) },
        leadingIcon = { Icon(painterResource(icon), null, Modifier.size(20.dp)) },
        onClick = onClick,
        modifier = Modifier.testTag(tag),
    )
}

/** A search's snippet: Hearth marks the match `<<like this>>`. */
internal fun marked(snippet: String): AnnotatedString = buildAnnotatedString {
    var rest = snippet
    while (true) {
        val open = rest.indexOf("<<")
        val close = if (open >= 0) rest.indexOf(">>", open + 2) else -1
        if (open < 0 || close < 0) break
        append(rest.substring(0, open))
        withStyle(SpanStyle(fontWeight = FontWeight.SemiBold)) { append(rest.substring(open + 2, close)) }
        rest = rest.substring(close + 2)
    }
    append(rest)
}

/** A folder's row: a tap opens it to its chats; its menu. */
@Composable
private fun FolderRow(
    model: CopilotModel,
    f: CopilotFolder,
    open: Boolean,
    onToggle: () -> Unit,
    onNew: () -> Unit,
    onProject: () -> Unit,
    onRename: () -> Unit,
) {
    var menu by remember { mutableStateOf(false) }
    val project = f.instructions.isNotEmpty() || f.files.isNotEmpty()
    ListItem(
        headlineContent = { Text(f.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        leadingContent = { Icon(painterResource(if (project) R.drawable.ic_copilot else R.drawable.ic_folder), null) },
        trailingContent = {
            Row {
                Icon(painterResource(if (open) R.drawable.ic_chevron_up else R.drawable.ic_chevron_down), null, Modifier.padding(12.dp).size(18.dp))
                Box {
                    IconButton(onClick = { menu = true }, modifier = Modifier.testTag("copilot-folder-menu:${f.name}")) {
                        Icon(painterResource(R.drawable.ic_more), stringResource(R.string.copilot_actions, f.name), Modifier.size(20.dp))
                    }
                    DropdownMenu(menu, onDismissRequest = { menu = false }) {
                        menuItem(R.string.copilot_new_chat, R.drawable.ic_compose, "copilot-folder-chat") { menu = false; onNew() }
                        menuItem(R.string.copilot_project, R.drawable.ic_settings, "copilot-folder-project") { menu = false; onProject() }
                        menuItem(R.string.rename, R.drawable.ic_edit, "copilot-folder-rename") { menu = false; onRename() }
                        menuItem(R.string.copilot_delete_folder, R.drawable.ic_delete, "copilot-folder-delete") { menu = false; model.removeFolder(f.id) }
                    }
                }
            }
        },
        modifier = Modifier.clickable(onClick = onToggle).testTag("copilot-folder:${f.name}"),
    )
}

/** A name asked for: its field (taken, the old name selected, so typing
 *  replaces it, as the iPhone's rename does; it had no caret, and words
 *  typed went in before the old name), Save and Cancel. */
@Composable
private fun NameDialog(title: Int, initial: String, onDismiss: () -> Unit, onSave: (String) -> Unit) {
    var name by remember { mutableStateOf(TextFieldValue(initial, TextRange(0, initial.length))) }
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(title)) },
        text = {
            OutlinedTextField(name, { name = it }, label = { Text(stringResource(R.string.copilot_name)) }, singleLine = true,
                modifier = Modifier.focusRequester(focus).testTag("copilot-name"))
        },
        confirmButton = { TextButton(onClick = { onSave(name.text) }, enabled = name.text.isNotBlank(), modifier = Modifier.testTag("copilot-name-save")) { Text(stringResource(R.string.save)) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(SharedR.string.cancel)) } },
    )
}

/** A folder as a project: instructions every chat in it is given, and
 *  files the Copilot reads when a question needs them. */
@Composable
private fun ProjectDialog(
    model: CopilotModel,
    f: CopilotFolder,
    pickFile: (onPick: (FileEntry) -> Unit) -> Unit,
    onDismiss: () -> Unit,
) {
    var instructions by remember { mutableStateOf(f.instructions) }
    val files = remember { mutableStateListOf<CopilotProjectFile>().apply { addAll(f.files) } }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(f.name) },
        text = {
            Column {
                OutlinedTextField(instructions, { instructions = it }, label = { Text(stringResource(R.string.copilot_instructions)) },
                    minLines = 3, maxLines = 8, modifier = Modifier.fillMaxWidth().testTag("copilot-project-instructions"))
                Text(stringResource(R.string.copilot_files), style = MaterialTheme.typography.labelLarge, modifier = Modifier.padding(top = 12.dp))
                files.forEach { p ->
                    ListItem(
                        headlineContent = { Text(p.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                        trailingContent = {
                            IconButton(onClick = { files.remove(p) }) { Icon(painterResource(R.drawable.ic_close), stringResource(R.string.copilot_remove)) }
                        },
                    )
                }
                TextButton(onClick = {
                    pickFile { e -> if (files.none { it.id == e.id }) files.add(CopilotProjectFile(e.id, e.name, e.path)) }
                }, enabled = files.size < 50, modifier = Modifier.testTag("copilot-project-add")) { Text(stringResource(R.string.copilot_add_files)) }
            }
        },
        confirmButton = {
            TextButton(onClick = { model.setProject(f.id, instructions.trim(), files.map { it.id }, onDismiss) }, modifier = Modifier.testTag("copilot-project-save")) {
                Text(stringResource(R.string.save))
            }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(SharedR.string.cancel)) } },
    )
}
