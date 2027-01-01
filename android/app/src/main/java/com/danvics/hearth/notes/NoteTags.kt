package com.danvics.hearth.notes

import com.danvics.hearth.shared.R as SharedR
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.core.NoteScopeArg
import com.danvics.hearth.ui.EmptyState
import com.danvics.hearth.ui.Gutter
import com.danvics.hearth.ui.hearthColours

/*
 * Tags in Notes, as Hearth's web shows them: an open note's under its
 * title ([NoteTagBar], [AddTagDialog]), and every tag with its count
 * beside the folders ([TagsList]), where a long press renames one
 * ([RenameTagDialog]). A tag's pages are a list like any folder's
 * (NoteScopeArg.Tag). What is a tag, and which are offered, the core says.
 */

/** The open note's tags: each opens its pages ([onTag]); in a note one may
 *  change, its cross takes it off and Add tag puts one on. Nothing in a
 *  read-only note without any. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun NoteTagBar(page: PageModel, onTag: (String) -> Unit, onAdd: () -> Unit, onRemove: (String) -> Unit) {
    if (page.tags.isEmpty() && !page.canEdit) return
    FlowRow(
        Modifier.fillMaxWidth().padding(horizontal = 20.dp).padding(bottom = 8.dp).testTag("note-tags"),
        horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp),
        itemVerticalAlignment = Alignment.CenterVertically,
    ) {
        for (tag in page.tags) {
            Row(Modifier.clip(CircleShape).background(hearthColours.fill), verticalAlignment = Alignment.CenterVertically) {
                Text(
                    "#$tag", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.primary,
                    maxLines = 1, overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false).clickable { onTag(tag) }
                        .padding(start = 14.dp, end = if (page.canEdit) 4.dp else 14.dp, top = 9.dp, bottom = 9.dp).testTag("note-tag:$tag"),
                )
                if (page.canEdit) {
                    Icon(
                        painterResource(R.drawable.ic_close), stringResource(R.string.remove_named, tag),
                        Modifier.clickable { onRemove(tag) }.padding(start = 8.dp, end = 12.dp, top = 11.dp, bottom = 11.dp).size(16.dp).testTag("note-tag-remove:$tag"),
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        }
        if (page.canEdit) {
            Row(
                Modifier.clip(CircleShape).clickable(onClick = onAdd).padding(horizontal = 8.dp, vertical = 9.dp).testTag("note-tag-add"),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(painterResource(R.drawable.ic_add), null, Modifier.size(16.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
                Spacer(Modifier.width(4.dp))
                Text(stringResource(R.string.add_tag), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
    }
}

/** A tag for the open note: typed, or one of those known. */
@Composable
fun AddTagDialog(page: PageModel, onDone: (String) -> Unit, onDismiss: () -> Unit) = TagDialog(
    stringResource(R.string.add_tag), stringResource(R.string.tag), stringResource(R.string.add), "", onDone, onDismiss,
) { typed ->
    for (tag in remember(typed, page.tags) { page.tagsOffered(typed) }) {
        Text(
            "#$tag", style = MaterialTheme.typography.bodyLarge,
            modifier = Modifier.fillMaxWidth().clickable { onDone(tag) }.padding(vertical = 12.dp).testTag("tag-offer:$tag"),
        )
    }
}

/** A new name for [tag], with the pages it is on and the tag it would
 *  become one with. */
@Composable
fun RenameTagDialog(model: NotesModel, tag: String, onDone: (String) -> Unit, onDismiss: () -> Unit) = TagDialog(
    stringResource(R.string.rename_named, "#$tag"), stringResource(R.string.name), stringResource(R.string.rename), tag, onDone, onDismiss,
) { typed ->
    val pages = model.tagCount(tag)
    val joined = remember(typed, model.tags) { model.tagJoined(tag, typed) }
    val on = pluralStringResource(R.plurals.on_pages, pages, pages)
    Text(
        if (joined == null) on else "$on. " + pluralStringResource(R.plurals.tag_joined, joined.count.toInt(), joined.tag, joined.count.toInt()),
        style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(top = 12.dp).testTag("tag-pages"),
    )
}

/** Asks for a tag's name, [initial] selected in the field; [under] is what
 *  goes with the name typed. */
@Composable
private fun TagDialog(
    title: String, label: String, confirm: String, initial: String,
    onDone: (String) -> Unit, onDismiss: () -> Unit, under: @Composable (String) -> Unit,
) {
    var value by remember { mutableStateOf(TextFieldValue(initial, TextRange(0, initial.length))) }
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    val typed = value.text.trim()
    val ok = typed.isNotEmpty() && typed != initial
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                OutlinedTextField(
                    value, { value = it }, singleLine = true, label = { Text(label) },
                    keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.None, autoCorrectEnabled = false, imeAction = ImeAction.Done),
                    keyboardActions = KeyboardActions(onDone = { if (ok) onDone(typed) }),
                    modifier = Modifier.fillMaxWidth().focusRequester(focus).testTag("tag-field"),
                )
                under(typed)
            }
        },
        confirmButton = { TextButton(onClick = { onDone(typed) }, enabled = ok, modifier = Modifier.testTag("tag-ok")) { Text(confirm) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(SharedR.string.cancel)) } },
    )
}

/** Every tag with how many pages have it, in the folders' place; [shown]
 *  is the list beside (tablets), marked. */
@Composable
fun TagsList(model: NotesModel, shown: NoteScopeArg?, onPick: (NoteScopeArg) -> Unit, onBack: () -> Unit) {
    Column(Modifier.fillMaxSize().testTag("notes-tags-list")) {
        Column(Modifier.fillMaxWidth().statusBarsPadding().padding(horizontal = Gutter)) {
            Row(Modifier.fillMaxWidth().height(52.dp), verticalAlignment = Alignment.CenterVertically) {
                BarIcon(R.drawable.ic_arrow_back, stringResource(R.string.folders), "tags-back", onClick = onBack)
            }
            Text(stringResource(R.string.tags), style = MaterialTheme.typography.displaySmall, modifier = Modifier.padding(top = 4.dp, bottom = 8.dp))
        }
        if (model.tags.isEmpty()) {
            EmptyState(R.drawable.ic_task_label, stringResource(R.string.no_tags))
            return@Column
        }
        LazyColumn(Modifier.fillMaxSize().testTag("tags-rows"), contentPadding = PaddingValues(start = Gutter, end = Gutter, bottom = 24.dp)) {
            itemsIndexed(model.tags, key = { _, t -> t.tag }) { i, t ->
                val top = if (i == 0) CARD else 0.dp
                val foot = if (i == model.tags.lastIndex) CARD else 0.dp
                Column(Modifier.clip(RoundedCornerShape(top, top, foot, foot)).background(hearthColours.fill)) {
                    val on = (shown as? NoteScopeArg.Tag)?.tag.equals(t.tag, ignoreCase = true)
                    FolderRow(
                        R.drawable.ic_task_label, MaterialTheme.colorScheme.primary, "#${t.tag}", t.count.toInt(), on, "tag:${t.tag}",
                        onLongClick = { model.editing = FolderEdit.TagSheet(t.tag) },
                    ) { onPick(NoteScopeArg.Tag(t.tag)) }
                    if (i < model.tags.lastIndex) HorizontalDivider(Modifier.padding(start = 56.dp), color = MaterialTheme.colorScheme.outlineVariant)
                }
            }
        }
    }
}

/** A tag's actions (a long press on it). */
@Composable
fun TagSheet(tag: String, onDismiss: () -> Unit, onRename: () -> Unit) {
    ActionSheet("tag-sheet", onDismiss, head = {
        Text(
            "#$tag", style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis,
            modifier = Modifier.fillMaxWidth().padding(horizontal = Gutter, vertical = 8.dp),
        )
    }) {
        SheetRow(R.drawable.ic_edit, stringResource(R.string.rename), "tag-rename", onClick = onRename)
    }
}
