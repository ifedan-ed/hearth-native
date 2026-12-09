package com.danvics.hearth.notes

import com.danvics.hearth.shared.R as SharedR
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.core.NoteBookInfo
import com.danvics.hearth.core.NoteFolderKind
import com.danvics.hearth.core.NoteScopeArg
import com.danvics.hearth.files.NameDialog
import com.danvics.hearth.ui.Gutter

/*
 * Notebooks and sections made, renamed, moved and deleted from the
 * folders, as Hearth's web offers them in its Notes sidebar: what each
 * folder allows ([Folders]), the question being asked ([FolderEdit], the
 * model's `editing`), and its sheets and dialogs ([FolderDialogs]). The
 * core makes each change on the device at once and sends it to Hearth
 * (queued offline); its Notes events redraw the lists.
 */

/** A notebook or a section, as the folders' actions name it. */
data class NoteFolder(val kind: NoteFolderKind, val id: Long, val name: String)

/** A folder change waiting for the person's answer. */
sealed interface FolderEdit {
    /** A long press's sheet of a folder's actions. */
    data class Sheet(val folder: NoteFolder) : FolderEdit

    /** A name for a new notebook. */
    data object NewNotebook : FolderEdit

    /** A name for a new section of notebook [book]. */
    data class NewSection(val book: Long) : FolderEdit

    /** A new name. */
    data class Rename(val folder: NoteFolder) : FolderEdit

    /** A new place among its siblings. */
    data class Move(val folder: NoteFolder) : FolderEdit

    /** Deleting (or leaving a shared notebook): confirmed first. */
    data class Delete(val folder: NoteFolder, val leave: Boolean) : FolderEdit
}

/** What a folder allows (the web's menu: hidden where Hearth refuses). */
data class FolderActions(
    val newSection: Boolean = false,
    val rename: Boolean = false,
    /** It has siblings to move among. */
    val move: Boolean = false,
    val delete: Boolean = false,
    /** Delete leaves it (a notebook shared with the person). */
    val leave: Boolean = false,
) {
    /** Nothing allowed (a section of a notebook one may only read). */
    val none: Boolean get() = !(newSection || rename || move || delete)
}

/** One place a folder can go: first ([after] 0), or after a sibling. */
data class FolderPlace(val after: Long, val name: String, val current: Boolean)

/** The folders' rules over the notebooks as the device has them. */
object Folders {
    /** What [folder] allows: a notebook of one's own everything; a shared
     *  one a new section (when it may be changed) and Leave; a section
     *  everything in a notebook one may change. Move needs a sibling. */
    fun actions(books: List<NoteBookInfo>, folder: NoteFolder): FolderActions = when (folder.kind) {
        NoteFolderKind.NOTEBOOK -> {
            val b = books.firstOrNull { it.id == folder.id }
            when {
                b == null -> FolderActions()
                b.shared -> FolderActions(newSection = b.canEdit, delete = true, leave = true)
                // The Notes notebook holding the default folder stays as it is.
                else -> FolderActions(
                    newSection = b.canEdit, rename = b.canEdit && !b.fixed,
                    move = b.canEdit && books.count { !it.shared } > 1, delete = b.canEdit && !b.fixed,
                )
            }
        }
        NoteFolderKind.SECTION -> {
            val b = books.firstOrNull { nb -> nb.sections.any { it.id == folder.id } }
            val s = b?.sections?.firstOrNull { it.id == folder.id }
            // The default folder, Notes, is never renamed or deleted (Apple Notes' Notes).
            if (b == null || s == null || !b.canEdit) FolderActions() else FolderActions(rename = !s.fixed, move = b.sections.size > 1, delete = !s.fixed)
        }
    }

    /** Where [folder] can go: first, then after each sibling (one's own
     *  notebooks, or its notebook's sections), its own place marked. */
    fun places(books: List<NoteBookInfo>, folder: NoteFolder): List<FolderPlace> {
        val siblings: List<Pair<Long, String>> = when (folder.kind) {
            NoteFolderKind.NOTEBOOK -> books.filter { !it.shared }.map { it.id to it.name }
            NoteFolderKind.SECTION -> books.firstOrNull { nb -> nb.sections.any { it.id == folder.id } }?.sections.orEmpty().map { it.id to it.name }
        }
        val at = siblings.indexOfFirst { it.first == folder.id }
        if (at < 0) return emptyList()
        val before = if (at == 0) 0L else siblings[at - 1].first
        return listOf(FolderPlace(0, "", before == 0L)) +
            siblings.filter { it.first != folder.id }.map { (id, name) -> FolderPlace(id, name, id == before) }
    }

    /** [scope] as it stands now: a placeholder Hearth has made since
     *  ([made]: placeholder to Hearth's id) becomes Hearth's id; a folder
     *  no longer here becomes every note. */
    fun current(books: List<NoteBookInfo>, scope: NoteScopeArg, made: Map<Long, Long>): NoteScopeArg = when (scope) {
        NoteScopeArg.All -> scope
        is NoteScopeArg.Notebook -> {
            val id = made[scope.id] ?: scope.id
            if (books.any { it.id == id }) NoteScopeArg.Notebook(id) else NoteScopeArg.All
        }
        is NoteScopeArg.Section -> {
            val id = made[scope.id] ?: scope.id
            if (books.any { nb -> nb.sections.any { it.id == id } }) NoteScopeArg.Section(id) else NoteScopeArg.All
        }
    }
}

/** The question of the folder change being asked ([NotesModel.editing]):
 *  a long press's sheet, a name, a place, a confirmation. */
@Composable
fun FolderDialogs(model: NotesModel) {
    val done = { model.editing = null }
    when (val e = model.editing) {
        null -> {}
        is FolderEdit.Sheet -> FolderSheet(model, e.folder)
        FolderEdit.NewNotebook -> NameDialog(R.string.new_notebook, R.string.create, "", onDismiss = done, onDone = {
            done()
            model.createNotebook(it)
        })
        is FolderEdit.NewSection -> NameDialog(R.string.new_section, R.string.create, "", onDismiss = done, onDone = {
            done()
            model.createSection(e.book, it)
        })
        is FolderEdit.Rename -> NameDialog(
            if (e.folder.kind == NoteFolderKind.NOTEBOOK) R.string.rename_notebook else R.string.rename_section,
            R.string.save, e.folder.name, onDismiss = done, onDone = {
                done()
                model.rename(e.folder, it)
            },
        )
        is FolderEdit.Move -> PlacesSheet(model, e.folder)
        is FolderEdit.Delete -> AlertDialog(
            onDismissRequest = done,
            title = { Text(stringResource(if (e.leave) R.string.leave_confirm else R.string.delete_confirm, e.folder.name)) },
            confirmButton = {
                TextButton(onClick = { done(); model.delete(e.folder) }, modifier = Modifier.testTag("folder-delete-ok")) {
                    Text(stringResource(if (e.leave) R.string.leave else R.string.delete), color = MaterialTheme.colorScheme.error)
                }
            },
            dismissButton = { TextButton(onClick = done) { Text(stringResource(SharedR.string.cancel)) } },
        )
    }
}

/** A folder's actions (a long press on it): New section, Rename, Move,
 *  then Delete (or Leave) in the danger colour. */
@Composable
private fun FolderSheet(model: NotesModel, folder: NoteFolder) {
    val can = model.actions(folder)
    val ask = { edit: FolderEdit -> model.editing = edit }
    ActionSheet("folder-sheet", { model.editing = null }, head = {
        Text(
            folder.name, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis,
            modifier = Modifier.fillMaxWidth().padding(horizontal = Gutter, vertical = 8.dp),
        )
    }) {
        if (can.newSection) SheetRow(R.drawable.ic_add, stringResource(R.string.new_section), "folder-new-section") { ask(FolderEdit.NewSection(folder.id)) }
        if (can.rename) SheetRow(R.drawable.ic_edit, stringResource(R.string.rename), "folder-rename") { ask(FolderEdit.Rename(folder)) }
        if (can.move) SheetRow(R.drawable.ic_folder_move, stringResource(R.string.move), "folder-move") { ask(FolderEdit.Move(folder)) }
        if (can.delete) {
            SheetRow(R.drawable.ic_delete, stringResource(if (can.leave) R.string.leave else R.string.delete), "folder-delete", MaterialTheme.colorScheme.error) {
                ask(FolderEdit.Delete(folder, can.leave))
            }
        }
    }
}

/** Where [folder] goes: Top, then after each sibling; its place checked. */
@Composable
private fun PlacesSheet(model: NotesModel, folder: NoteFolder) {
    val done = { model.editing = null }
    ActionSheet("folder-places", done, head = {
        Text(
            stringResource(R.string.move_named, folder.name), style = MaterialTheme.typography.titleMedium, maxLines = 1,
            overflow = TextOverflow.Ellipsis, modifier = Modifier.fillMaxWidth().padding(horizontal = Gutter, vertical = 8.dp),
        )
    }) {
        val places = model.places(folder)
        for (p in places) {
            if (p.after != 0L && p == places[1]) {
                Text(
                    stringResource(R.string.after), style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(start = Gutter, top = 12.dp, bottom = 4.dp),
                )
            }
            val label = if (p.after == 0L) stringResource(R.string.top) else p.name
            Row(
                Modifier.fillMaxWidth().heightIn(min = 52.dp)
                    .clickable { done(); if (!p.current) model.move(folder, p.after) }
                    .padding(horizontal = Gutter).testTag("place:${if (p.after == 0L) "top" else p.name}"),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(label, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f))
                if (p.current) {
                    Spacer(Modifier.width(16.dp))
                    Icon(painterResource(R.drawable.ic_check), null, Modifier.size(20.dp), tint = MaterialTheme.colorScheme.primary)
                }
            }
        }
    }
}
