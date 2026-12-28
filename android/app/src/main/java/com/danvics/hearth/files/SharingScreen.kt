package com.danvics.hearth.files

import com.danvics.hearth.shared.R as SharedR
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.core.RecipientKind
import com.danvics.hearth.core.ShareEntry
import com.danvics.hearth.core.ShareRole
import com.danvics.hearth.ui.tagsAsIds
import java.time.Instant
import java.time.ZoneOffset

/** A role's words, as the web's. */
fun roleLabel(r: ShareRole): Int = when (r) {
    ShareRole.VIEW -> R.string.role_view
    ShareRole.EDIT -> R.string.role_edit
    ShareRole.UPLOAD -> R.string.role_upload
    ShareRole.CUSTOM -> R.string.role_custom
}

/** The role words of Hearth's Incoming.role. */
fun roleLabel(server: String): Int = when (server) {
    "edit" -> R.string.role_edit
    "upload" -> R.string.role_upload
    "custom" -> R.string.role_custom
    else -> R.string.role_view
}

/**
 * Sharing one item: its links (role, password, end date, copy, delete)
 * and people (role, may share on, stop), and adding people found by name
 * or address with a role.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SharingScreen(model: SharingModel, onClose: () -> Unit) {
    BackHandler(onBack = onClose)
    val context = LocalContext.current
    var query by remember { mutableStateOf("") }
    var newRole by remember { mutableStateOf(ShareRole.VIEW) }
    var options by remember { mutableStateOf<ShareEntry?>(null) }
    var deleting by remember { mutableStateOf<ShareEntry?>(null) }
    var askPassword by remember { mutableStateOf(false) }
    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(model.item.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                navigationIcon = { IconButton(onClick = onClose, modifier = Modifier.testTag("sharing-close")) { Icon(painterResource(R.drawable.ic_arrow_back), stringResource(SharedR.string.back)) } },
            )
        },
    ) { padding ->
        // Each list is read once per composition, and the list's blocks
        // never come and go: an item read from the model's live list, or a
        // block added while Sharing was busy, could disagree with the count
        // the list was measured with (IndexOutOfBounds in the list's
        // measure, seen as a link was made and a person added).
        val links = model.links
        val people = model.people
        val found = model.found
        val busy = model.busy
        val problem = model.problem
        LazyColumn(Modifier.padding(padding).fillMaxSize().testTag("sharing")) {
            item(key = "busy") { if (busy) LinearProgressIndicator(Modifier.fillMaxWidth()) }
            item(key = "problem") {
                problem?.let { p ->
                    Text(p.ifEmpty { stringResource(SharedR.string.error_offline) }, color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(16.dp))
                }
            }
            item { Section(R.string.links) }
            items(links.size) { i ->
                val s = links[i]
                ShareRow(
                    title = s.withName.ifEmpty { stringResource(R.string.link) },
                    sub = listOfNotNull(
                        // The address's last letters tell links without a
                        // label apart.
                        s.url.takeIf { it.isNotEmpty() }?.let { "…" + it.takeLast(6) },
                        if (s.hasPassword) stringResource(R.string.link_password) else null,
                        // The day in UTC, which is what Hearth ends it with
                        // (and what Link options shows).
                        if (s.expiresMs > 0) EntryText.date(s.expiresMs, zone = ZoneOffset.UTC) else null,
                        stringResource(R.string.downloads_n, s.downloads),
                    ).joinToString(" · "),
                    icon = R.drawable.ic_link,
                    share = s,
                    roles = model.roles(link = true),
                    onRole = { model.setRole(s, it) },
                    tag = "link-$i",
                ) { close ->
                    DropdownMenuItem(text = { Text(stringResource(R.string.copy_link)) }, onClick = { close(); copy(context, s.url) }, modifier = Modifier.testTag("copy-link"))
                    DropdownMenuItem(text = { Text(stringResource(R.string.link_password) + " · " + stringResource(R.string.link_expires)) }, onClick = { close(); options = s }, modifier = Modifier.testTag("link-options"))
                    DropdownMenuItem(text = { Text(stringResource(R.string.delete_link)) }, onClick = { close(); deleting = s }, modifier = Modifier.testTag("delete-link"))
                }
            }
            item {
                // Where every link needs a password, it is asked first.
                if (model.rules.allowed) Row(Modifier.padding(horizontal = 16.dp, vertical = 4.dp)) {
                    FilledTonalButton(onClick = { if (model.rules.password) askPassword = true else model.link(ShareRole.VIEW) }, enabled = model.canShare && !model.busy, modifier = Modifier.testTag("create-link")) {
                        Icon(painterResource(R.drawable.ic_link), null)
                        Text(stringResource(R.string.create_link), Modifier.padding(start = 8.dp))
                    }
                }
            }
            item { Section(R.string.people) }
            items(people.size) { i ->
                val s = people[i]
                ShareRow(
                    title = s.withName,
                    sub = kindLabel(s.kind)?.let { stringResource(it) },
                    icon = R.drawable.ic_people,
                    share = s,
                    roles = model.roles(link = false),
                    onRole = { model.setRole(s, it) },
                    tag = "person-$i",
                ) { close ->
                    // The switch stays in sight as it changes: this one
                    // keeps the menu open.
                    DropdownMenuItem(
                        text = { Text(stringResource(R.string.may_share_on)) },
                        trailingIcon = { Switch(checked = s.reshare, onCheckedChange = null) },
                        onClick = { model.setReshare(s, !s.reshare) },
                        modifier = Modifier.testTag("reshare"),
                    )
                    DropdownMenuItem(text = { Text(stringResource(R.string.stop_sharing)) }, onClick = { close(); model.unshare(s) }, modifier = Modifier.testTag("stop-sharing"))
                }
            }
            item(key = "add-people") {
                if (model.canShare) {
                    Row(Modifier.padding(horizontal = 16.dp), verticalAlignment = Alignment.CenterVertically) {
                        OutlinedTextField(
                            query, { query = it; model.find(it) }, singleLine = true,
                            label = { Text(stringResource(R.string.add_people)) },
                            modifier = Modifier.weight(1f).testTag("recipient-field"),
                        )
                        RolePicker(newRole, model.roles(link = false), Modifier.testTag("new-role")) { newRole = it }
                    }
                }
            }
            items(if (model.canShare) found.size else 0) { i ->
                val r = found[i]
                ListItem(
                    headlineContent = { Text(r.name) },
                    supportingContent = (r.sub.ifEmpty { null } ?: kindLabel(r.kind)?.let { stringResource(it) })?.let { { Text(it) } },
                    leadingContent = { Icon(painterResource(R.drawable.ic_people), null) },
                    modifier = Modifier.clickable {
                        model.shareWith(r, newRole)
                        query = ""
                    }.testTag("recipient:${r.name}"),
                )
            }
        }
    }
    // Asked once, as on the web: whoever has the address loses it, and a
    // new link has another.
    deleting?.let { s ->
        AlertDialog(
            onDismissRequest = { deleting = null },
            // A dialog is a window of its own: its tags are ids for the
            // live walk only when it says so itself.
            modifier = Modifier.tagsAsIds(),
            title = { Text(stringResource(R.string.delete_link_confirm)) },
            confirmButton = {
                TextButton(onClick = { deleting = null; model.unshare(s) }, modifier = Modifier.testTag("delete-link-ok")) {
                    Text(stringResource(R.string.delete_link), color = MaterialTheme.colorScheme.error)
                }
            },
            dismissButton = { TextButton(onClick = { deleting = null }) { Text(stringResource(SharedR.string.cancel)) } },
        )
    }
    if (askPassword) NewLinkPassword(onDone = { askPassword = false; model.link(ShareRole.VIEW, it) }, onDismiss = { askPassword = false })
    options?.let { s -> LinkOptions(s, onDone = { pw, end -> model.setLinkOptions(s, pw, end); options = null }, onDismiss = { options = null }) }
}

@Composable
private fun Section(label: Int) {
    Text(stringResource(label), style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(start = 16.dp, top = 16.dp, bottom = 4.dp))
}

/** One share: who or which link, its role (a menu), and its own menu
 *  ([menu] is given what closes it). */
@Composable
private fun ShareRow(
    title: String, sub: String?, icon: Int, share: ShareEntry, roles: List<ShareRole>, onRole: (ShareRole) -> Unit, tag: String,
    menu: @Composable (close: () -> Unit) -> Unit,
) {
    var open by remember { mutableStateOf(false) }
    ListItem(
        headlineContent = { Text(title, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        supportingContent = sub?.takeIf { it.isNotEmpty() }?.let { { Text(it) } }, // whole at the largest text size too
        leadingContent = { Icon(painterResource(icon), null) },
        trailingContent = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (share.mine) RolePicker(share.role, roles, Modifier.testTag("$tag-role"), onRole) else Text(stringResource(roleLabel(share.role)))
                if (share.mine) {
                    Box {
                        IconButton(onClick = { open = true }, modifier = Modifier.testTag("$tag-menu")) { Icon(painterResource(R.drawable.ic_more), stringResource(R.string.more)) }
                        // Each item closes the menu itself (close): an item
                        // takes its own tap, so a tap handler around the
                        // items never ran and the menu stayed open over the
                        // screen after Copy link.
                        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
                            menu { open = false }
                        }
                    }
                }
            }
        },
        modifier = Modifier.testTag(tag),
    )
    HorizontalDivider(Modifier.padding(start = 56.dp))
}

/** A role, shown and changed through a menu. */
@Composable
private fun RolePicker(role: ShareRole, roles: List<ShareRole>, modifier: Modifier, onPick: (ShareRole) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box(modifier) {
        TextButton(onClick = { open = true }) { Text(stringResource(roleLabel(role))) }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            for (r in roles) {
                DropdownMenuItem(
                    text = { Text(stringResource(roleLabel(r))) },
                    onClick = {
                        open = false
                        if (r != role) onPick(r)
                    },
                    modifier = Modifier.testTag("role:${r.name.lowercase()}"),
                )
            }
        }
    }
}

/** The password of a link about to be made, where the organisation asks
 *  one of every link. */
@Composable
private fun NewLinkPassword(onDone: (String) -> Unit, onDismiss: () -> Unit) {
    var password by remember { mutableStateOf("") }
    AlertDialog(
        onDismissRequest = onDismiss,
        modifier = Modifier.tagsAsIds(),
        title = { Text(stringResource(R.string.create_link)) },
        text = {
            OutlinedTextField(password, { password = it }, singleLine = true, label = { Text(stringResource(R.string.link_password)) }, modifier = Modifier.testTag("new-link-password"))
        },
        confirmButton = {
            TextButton(enabled = password.isNotBlank(), onClick = { onDone(password) }, modifier = Modifier.testTag("new-link-ok")) { Text(stringResource(R.string.create_link)) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(SharedR.string.cancel)) } },
    )
}

/** A link's password and end date. */
@Composable
private fun LinkOptions(s: ShareEntry, onDone: (String?, String?) -> Unit, onDismiss: () -> Unit) {
    var password by remember { mutableStateOf("") }
    var removePassword by remember { mutableStateOf(false) }
    val current = if (s.expiresMs > 0) Instant.ofEpochMilli(s.expiresMs).atZone(ZoneOffset.UTC).toLocalDate().toString() else ""
    var end by remember { mutableStateOf(current) }
    val endOk = end.isEmpty() || Regex("\\d{4}-\\d{2}-\\d{2}").matches(end)
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.links)) },
        text = {
            Column {
                OutlinedTextField(password, { password = it }, singleLine = true, label = { Text(stringResource(R.string.link_password)) }, modifier = Modifier.testTag("link-password"))
                if (s.hasPassword) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Switch(removePassword, { removePassword = it })
                        Text(stringResource(R.string.remove_password), Modifier.padding(start = 8.dp))
                    }
                }
                OutlinedTextField(
                    end, { end = it }, singleLine = true, isError = !endOk,
                    label = { Text(stringResource(R.string.link_expires)) }, placeholder = { Text("YYYY-MM-DD") },
                    modifier = Modifier.testTag("link-end"),
                )
            }
        },
        confirmButton = {
            TextButton(
                enabled = endOk,
                onClick = {
                    val pw = when {
                        removePassword -> ""
                        password.isNotEmpty() -> password
                        else -> null
                    }
                    val e = when {
                        end == current -> null
                        end.isEmpty() -> "none"
                        else -> end
                    }
                    onDone(pw, e)
                },
                modifier = Modifier.testTag("link-options-ok"),
            ) { Text(stringResource(R.string.save)) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(SharedR.string.cancel)) } },
    )
}

private fun kindLabel(kind: String): Int? = when (kind) {
    "group" -> R.string.kind_group
    "team" -> R.string.kind_team
    "email" -> R.string.kind_guest
    "remote" -> R.string.kind_remote
    else -> null
}

private fun kindLabel(kind: RecipientKind): Int? = when (kind) {
    RecipientKind.GROUP -> R.string.kind_group
    RecipientKind.TEAM -> R.string.kind_team
    RecipientKind.GUEST -> R.string.kind_guest
    RecipientKind.REMOTE -> R.string.kind_remote
    RecipientKind.USER -> null
}

private fun copy(context: Context, url: String) {
    context.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("link", url))
}

