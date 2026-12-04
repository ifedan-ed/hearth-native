package com.danvics.hearth.notes

import android.content.Context
import android.content.Intent
import android.graphics.BitmapFactory
import android.provider.DocumentsContract
import android.util.LruCache
import android.webkit.MimeTypeMap
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.TextFieldBuffer
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.InkDrawing
import com.danvics.hearth.core.NoteEditorInterface
import com.danvics.hearth.core.NoteLineKind
import com.danvics.hearth.provider.HearthDocumentsProvider
import com.danvics.hearth.ui.hearthColours
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * The files a page points at (pictures, files, drawings), on the device:
 * the core's copy, fetched from Hearth the first time. [version] grows
 * when a drawing is saved, so its preview reads it again.
 */
class PageFiles(val core: HearthInterface, val editor: NoteEditorInterface) {
    /** A [src]'s path in Files. */
    fun path(src: String): String = editor.filePath(src)

    /** A [src]'s copy on the device, or null when it cannot be had now
     *  (offline and never fetched). */
    suspend fun local(src: String): String? = withContext(Dispatchers.IO) {
        try {
            core.notesFile(path(src))
        } catch (e: CoreException) {
            null
        }
    }

    /** A drawing's strokes. */
    suspend fun ink(src: String): InkDrawing? = withContext(Dispatchers.IO) {
        try {
            core.notesReadInk(path(src))
        } catch (e: CoreException) {
            null
        }
    }

    /** Opens [src] in Android's viewer for its kind (through Hearth's
     *  documents provider, as Files does). */
    fun view(context: Context, src: String, name: String) {
        val uri = DocumentsContract.buildDocumentUri(HearthDocumentsProvider.authority(context), path(src))
        val ext = name.substringAfterLast('.', src.substringAfterLast('.', "")).lowercase()
        val mime = MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext) ?: "application/octet-stream"
        val intent = Intent(Intent.ACTION_VIEW).setDataAndType(uri, mime).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        try {
            context.startActivity(Intent.createChooser(intent, name))
        } catch (e: android.content.ActivityNotFoundException) {
            // No viewer on the device for this kind.
        }
    }
}

/** Pictures decoded, by local path and width: a page scrolled back draws
 *  from memory. */
private val pictures = LruCache<String, ImageBitmap>(24)

/**
 * A block that is not a line of text: a table, a picture, a file, a
 * drawing, a line across, or a node the editor shows but does not edit.
 * A long press offers to remove it ([onMenu]).
 */
@Composable
fun BlockLine(
    line: Line,
    model: PageModel,
    fields: Fields,
    files: PageFiles,
    type: PageType,
    focused: Long?,
    onFocus: (Long) -> Unit,
    onDraw: (Line) -> Unit,
    onMenu: (Line) -> Unit,
) {
    Box(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 6.dp).testTag("block:${line.key}")) {
        when (line.kind) {
            NoteLineKind.TABLE -> TableBlock(line, model, fields, type, focused, onFocus, onMenu)
            NoteLineKind.IMAGE, NoteLineKind.SKETCH -> PictureBlock(line, files, onMenu)
            NoteLineKind.ATTACHMENT -> FileBlock(line, files, onMenu)
            NoteLineKind.INK -> InkBlock(line, files, onDraw, onMenu)
            NoteLineKind.RULE -> HorizontalDivider(Modifier.padding(vertical = 10.dp), color = MaterialTheme.colorScheme.outline)
            else -> Text(line.other, style = type.body.copy(color = type.muted), modifier = Modifier.background(type.codeFill, RoundedCornerShape(8.dp)).padding(12.dp).fillMaxWidth())
        }
    }
}

/** A picture, as wide as the page (never wider than it is), its corners
 *  rounded; a tap opens it in the system's viewer. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun PictureBlock(line: Line, files: PageFiles, onMenu: (Line) -> Unit) {
    val context = LocalContext.current
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val px = with(LocalDensity.current) { maxWidth.roundToPx() }
        val picture by produceState<ImageBitmap?>(null, line.src, px) {
            val local = files.local(line.src) ?: return@produceState
            val key = "$local|$px"
            value = pictures.get(key) ?: withContext(Dispatchers.IO) { decode(local, px) }?.also { pictures.put(key, it) }
        }
        val p = picture
        val shape = RoundedCornerShape(12.dp)
        val tap = Modifier.combinedClickable(onClick = { files.view(context, line.src, line.name.ifEmpty { line.src.substringAfterLast('/') }) }, onLongClick = { onMenu(line) })
        if (p != null) {
            val wide = with(LocalDensity.current) { p.width.toDp() }
            Image(
                p, line.name, Modifier.widthIn(max = wide).fillMaxWidth().aspectRatio(p.width.toFloat() / p.height).clip(shape).then(tap).testTag("picture:${line.src}"),
                contentScale = ContentScale.Fit,
            )
        } else {
            Box(Modifier.fillMaxWidth().height(160.dp).background(hearthColours.fill, shape).then(tap), contentAlignment = Alignment.Center) {
                Icon(painterResource(R.drawable.ic_image), null, Modifier.size(32.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
    }
}

/** [path] decoded at no more than about [width] pixels across. */
private fun decode(path: String, width: Int): ImageBitmap? {
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeFile(path, bounds)
    if (bounds.outWidth <= 0) return null
    var sample = 1
    while (bounds.outWidth / (sample * 2) >= width) sample *= 2
    return BitmapFactory.decodeFile(path, BitmapFactory.Options().apply { inSampleSize = sample })?.asImageBitmap()
}

/** A file beside the page: a soft card with its kind's icon and name; a
 *  tap opens it. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun FileBlock(line: Line, files: PageFiles, onMenu: (Line) -> Unit) {
    val context = LocalContext.current
    val name = line.name.ifEmpty { line.src.substringAfterLast('/') }
    Surface(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp))
            .combinedClickable(onClick = { files.view(context, line.src, name) }, onLongClick = { onMenu(line) })
            .testTag("file:$name"),
        shape = RoundedCornerShape(12.dp),
        color = hearthColours.fill,
    ) {
        Row(Modifier.padding(horizontal = 14.dp, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(painterResource(fileIcon(name)), null, Modifier.size(28.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
            Spacer(Modifier.width(12.dp))
            Text(name, style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
        }
    }
}

/** A file's icon by its extension (the Files list's icons). */
private fun fileIcon(name: String): Int = when (name.substringAfterLast('.', "").lowercase()) {
    "pdf" -> R.drawable.ic_file_pdf
    "png", "jpg", "jpeg", "gif", "webp", "heic" -> R.drawable.ic_file_image
    "mp4", "mov", "webm", "mkv" -> R.drawable.ic_file_video
    "mp3", "m4a", "wav", "ogg", "flac" -> R.drawable.ic_file_music
    "doc", "docx", "odt", "rtf", "txt", "md" -> R.drawable.ic_file_document
    "xls", "xlsx", "ods", "csv" -> R.drawable.ic_file_sheet
    "ppt", "pptx", "odp" -> R.drawable.ic_file_slides
    "zip", "7z", "tar", "gz" -> R.drawable.ic_file_archive
    else -> R.drawable.ic_file
}

/** A drawing on the page as Hearth's web draws it (its own outlines,
 *  scaled to fit the column), straight on the page; a tap opens it to
 *  draw. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun InkBlock(line: Line, files: PageFiles, onDraw: (Line) -> Unit, onMenu: (Line) -> Unit) {
    val read by produceState<InkDrawing?>(null, line.src) { value = files.ink(line.src) }
    val d = InkSaves.latest(line.src) ?: read
    // The ink sits on the page as Apple Notes shows it: no card around it,
    // the drawing's area alone is the tap target.
    val modifier = Modifier
        .fillMaxWidth()
        .combinedClickable(interactionSource = null, indication = null, onClick = { onDraw(line) }, onLongClick = { onMenu(line) })
        .testTag("ink:${line.src}")
    if (d == null) {
        Box(modifier.height(120.dp))
    } else {
        InkPicture(d, modifier.aspectRatio((d.width / d.height.coerceAtLeast(1.0)).toFloat().coerceAtLeast(0.2f)))
    }
}

/** The narrowest a table's cell gets before the table scrolls sideways. */
private val CELL_MIN = 96.dp

/** A table, its cells edited in place. Under a table whose cell holds
 *  the caret: add and remove rows and columns. */
@Composable
private fun TableBlock(
    line: Line,
    model: PageModel,
    fields: Fields,
    type: PageType,
    focused: Long?,
    onFocus: (Long) -> Unit,
    onMenu: (Line) -> Unit,
) {
    val edge = MaterialTheme.colorScheme.outline
    val cellAt = line.table.withIndex().firstNotNullOfOrNull { (r, row) -> row.indexOfFirst { it.key == focused }.takeIf { it >= 0 }?.let { r to it } }
    Column {
        // Cells share the page's width; past a few columns each keeps a
        // readable width and the table scrolls sideways.
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            val columns = line.table.firstOrNull()?.size ?: 1
            val cell = maxOf(maxWidth / columns, CELL_MIN)
            val wide = cell * columns > maxWidth
            Column(
                Modifier
                    .then(if (wide) Modifier.horizontalScroll(rememberScrollState()) else Modifier)
                    .border(1.dp, edge, RoundedCornerShape(8.dp))
                    .clip(RoundedCornerShape(8.dp)),
            ) {
                for ((r, row) in line.table.withIndex()) {
                    // Each row draws its own hairlines (the line above it and
                    // those between its cells, its full height), so they meet
                    // without gaps whatever the rows' heights.
                    Row(
                        Modifier.drawBehind {
                            val w = 1.dp.toPx()
                            if (r > 0) drawLine(edge, Offset(0f, 0f), Offset(size.width, 0f), strokeWidth = w)
                            for (c in 1 until row.size) {
                                val x = (cell * c).toPx()
                                drawLine(edge, Offset(x, 0f), Offset(x, size.height), strokeWidth = w)
                            }
                        },
                    ) {
                        for (c in row) TableCell(line.key, c, model, fields, type, onFocus, Modifier.width(cell))
                    }
                }
            }
        }
        if (cellAt != null && model.canEdit) {
            val (r, c) = cellAt
            Row(Modifier.padding(top = 4.dp), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                TableAction(R.drawable.ic_row_add, R.string.add_row, "table-add-row") { model.addRow(line.key, r) }
                TableAction(R.drawable.ic_column_add, R.string.add_column, "table-add-column") { model.addColumn(line.key, c) }
                TableAction(R.drawable.ic_row_delete, R.string.delete_row, "table-delete-row") { model.deleteRow(line.key, r) }
                TableAction(R.drawable.ic_column_delete, R.string.delete_column, "table-delete-column") { model.deleteColumn(line.key, c) }
                TableAction(R.drawable.ic_more, R.string.more, "table-more") { onMenu(line) }
            }
        }
    }
}

@Composable
private fun TableAction(icon: Int, label: Int, tag: String, onClick: () -> Unit) {
    IconButton(onClick = onClick, modifier = Modifier.testTag(tag)) {
        Icon(painterResource(icon), stringResource(label), tint = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** A cell's typing, before its field takes it: told to the page model
 *  (which finds the cell by its key, wherever rows have moved it). */
private class CellInput(private val model: PageModel, private val table: Long, private val cell: Long) : InputTransformation {
    override fun TextFieldBuffer.transformInput() {
        val old = originalText
        val now = asCharSequence()
        if (old.toString() == now.toString()) return
        val l = model.line(table) ?: return
        val (r, c) = l.table.withIndex().firstNotNullOfOrNull { (r, row) -> row.indexOfFirst { it.key == cell }.takeIf { it >= 0 }?.let { r to it } } ?: return
        val change = changeOf(old, now, selection.max)
        model.typeCell(table, r, c, change)
        if ('\n' in change.inserted) revertAllChanges()
    }
}

@Composable
private fun TableCell(table: Long, cell: Cell, model: PageModel, fields: Fields, type: PageType, onFocus: (Long) -> Unit, modifier: Modifier) {
    val state = fields.state(cell.key, cell.styled.text)
    LaunchedEffect(cell.styled.text) { fields.sync(state, cell.styled.text) }
    val styled = rememberUpdatedState(cell.styled)
    val output = remember(cell.key, type) { MarksOutput(styled, type) }
    val input = remember(cell.key) { CellInput(model, table, cell.key) }
    val style = type.body.copy(fontSize = type.body.fontSize * 0.94f).let { if (cell.header) it.copy(fontWeight = FontWeight.SemiBold) else it }
    BasicTextField(
        state = state,
        modifier = modifier
            .padding(horizontal = 10.dp, vertical = 10.dp)
            .focusRequester(fields.requester(cell.key))
            .onFocusChanged { if (it.isFocused) onFocus(cell.key) }
            .testTag("cell:${cell.key}"),
        readOnly = !model.canEdit,
        inputTransformation = input,
        outputTransformation = output,
        textStyle = style,
        cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
    )
}

/** Moves the caret of [state] to [at] (clamped). */
internal fun androidx.compose.foundation.text.input.TextFieldState.caretTo(at: Int) {
    edit { selection = TextRange(at.coerceIn(0, length)) }
}
