package com.danvics.hearth.notes

import android.content.Context
import android.content.Intent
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
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.NoteBookInfo
import com.danvics.hearth.core.NoteRow
import com.danvics.hearth.ui.Gutter
import com.danvics.hearth.ui.hex

/**
 * A bottom sheet in Hearth's shape (docs/design.md, "Sheets"): [head]
 * (the item), then one 52 dp row per action.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ActionSheet(tag: String, onDismiss: () -> Unit, head: (@Composable () -> Unit)? = null, rows: @Composable () -> Unit) {
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = sheet, containerColor = MaterialTheme.colorScheme.surfaceContainer) {
        Column(Modifier.navigationBarsPadding().padding(bottom = 8.dp).testTag(tag)) {
            if (head != null) {
                head()
                HorizontalDivider(Modifier.padding(vertical = 4.dp), color = MaterialTheme.colorScheme.outlineVariant)
            }
            rows()
        }
    }
}

/** One action of a sheet: the icon at the gutter in the muted colour (or
 *  [colour]), the label in body text. */
@Composable
fun SheetRow(icon: Int, label: String, tag: String, colour: Color? = null, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 52.dp).clickable(onClick = onClick).padding(horizontal = Gutter).testTag(tag),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(painterResource(icon), null, Modifier.size(24.dp), tint = colour ?: MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.width(16.dp))
        Text(label, style = MaterialTheme.typography.bodyLarge, color = colour ?: MaterialTheme.colorScheme.onSurface)
    }
}

/** A note's head in its sheet: the title and where it lives. */
@Composable
private fun NoteHead(row: NoteRow) {
    Column(Modifier.fillMaxWidth().padding(horizontal = Gutter, vertical = 8.dp)) {
        Text(DiaryDays.title(row).ifBlank { stringResource(R.string.new_note) }, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text("${row.notebook} · ${row.section}", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1)
    }
}

/** A note's actions (a long press on its row, the editor's More): Pin,
 *  Move to folder, Share, Delete last in the danger colour. */
@Composable
fun NoteSheet(row: NoteRow, onDismiss: () -> Unit, onPin: () -> Unit, onMove: () -> Unit, onShare: () -> Unit, onDelete: () -> Unit) {
    ActionSheet("note-sheet", onDismiss, head = { NoteHead(row) }) {
        if (row.pinned) {
            SheetRow(R.drawable.ic_pin_off, stringResource(R.string.unpin), "note-unpin") { onDismiss(); onPin() }
        } else {
            SheetRow(R.drawable.ic_pin, stringResource(R.string.pin), "note-pin") { onDismiss(); onPin() }
        }
        SheetRow(R.drawable.ic_folder_move, stringResource(R.string.move_to_folder), "note-move") { onDismiss(); onMove() }
        SheetRow(R.drawable.ic_share, stringResource(R.string.share), "note-share") { onDismiss(); onShare() }
        SheetRow(R.drawable.ic_delete, stringResource(R.string.delete), "note-delete", MaterialTheme.colorScheme.error) { onDismiss(); onDelete() }
    }
}

/** Where a note can go: every section the person may add to, under its
 *  notebook; the note's own section is marked. */
@Composable
fun MoveSheet(books: List<NoteBookInfo>, current: Long, onDismiss: () -> Unit, onMove: (Long) -> Unit) {
    ActionSheet("move-sheet", onDismiss) {
        LazyColumn {
            for (b in books.filter { it.canEdit }) {
                val days = b.sections.singleOrNull()?.takeIf { b.diary }
                if (days != null) {
                    item(key = "section-${days.id}") { PlaceRow(R.drawable.ic_app_calendar, MaterialTheme.colorScheme.primary, b.name, days.id == current) { onDismiss(); onMove(days.id) } }
                    continue
                }
                item(key = "book-${b.id}") {
                    Text(b.name, style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(start = Gutter, top = 12.dp, bottom = 4.dp))
                }
                for (s in b.sections) {
                    item(key = "section-${s.id}") {
                        PlaceRow(R.drawable.ic_folder, sectionColour(s.color), s.name, s.id == current) { onDismiss(); onMove(s.id) }
                    }
                }
            }
        }
    }
}

/** A place a note can go; the one it is in is checked. */
@Composable
private fun PlaceRow(icon: Int, tint: Color, name: String, current: Boolean, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 52.dp).clickable(enabled = !current, onClick = onClick)
            .padding(horizontal = Gutter).testTag("move-to:$name"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(painterResource(icon), null, Modifier.size(24.dp), tint = tint)
        Spacer(Modifier.width(16.dp))
        Text(name, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f))
        if (current) Icon(painterResource(R.drawable.ic_check), null, Modifier.size(20.dp), tint = MaterialTheme.colorScheme.primary)
    }
}

/** A section's folder colour: its own when it has one, else the folder blue. */
@Composable
fun sectionColour(c: String): Color =
    if (c.length == 7 && c.startsWith("#")) hex(c) else com.danvics.hearth.ui.hearthColours.folder

/** The editor's attach sheet: photos, a photo taken now, a scan, a file. */
@Composable
fun AttachSheet(onDismiss: () -> Unit, onPhotos: () -> Unit, onCamera: () -> Unit, onScan: () -> Unit, onFile: () -> Unit) {
    ActionSheet("attach-sheet", onDismiss) {
        SheetRow(R.drawable.ic_image_add, stringResource(R.string.photos_videos), "attach-photos") { onDismiss(); onPhotos() }
        SheetRow(R.drawable.ic_camera, stringResource(R.string.take_photo), "attach-camera") { onDismiss(); onCamera() }
        SheetRow(R.drawable.ic_scan, stringResource(R.string.scan), "attach-scan") { onDismiss(); onScan() }
        SheetRow(R.drawable.ic_attach, stringResource(R.string.attach_file), "attach-file") { onDismiss(); onFile() }
    }
}

/** A block's menu (a long press on a picture, file, drawing or table). */
@Composable
fun BlockSheet(onDismiss: () -> Unit, onRemove: () -> Unit) {
    ActionSheet("block-sheet", onDismiss) {
        SheetRow(R.drawable.ic_delete, stringResource(R.string.delete), "block-delete", MaterialTheme.colorScheme.error) { onDismiss(); onRemove() }
    }
}

/**
 * Shares a note's words through Android's share sheet: the open page's
 * lines when [text] is given, else the note's own from the device (a
 * page never opened here shares its title and first words).
 */
fun shareNote(context: Context, core: HearthInterface, row: NoteRow, text: String? = null) {
    val title = DiaryDays.title(row)
    val words = text ?: try {
        val e = core.notesOpen(row.id)
        val lines = PageModel(e).lines.toList()
        e.closePage()
        plainText(title, lines).ifBlank { listOf(title, row.snippet).filter { it.isNotBlank() }.joinToString("\n") }
    } catch (e: com.danvics.hearth.core.CoreException) {
        listOf(title, row.snippet).filter { it.isNotBlank() }.joinToString("\n")
    }
    val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, words).putExtra(Intent.EXTRA_SUBJECT, title)
    context.startActivity(Intent.createChooser(send, title))
}
