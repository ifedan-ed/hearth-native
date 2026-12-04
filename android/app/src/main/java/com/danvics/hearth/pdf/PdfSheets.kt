package com.danvics.hearth.pdf

import android.graphics.Bitmap
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.itemsIndexed
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.core.PdfHit
import com.danvics.hearth.core.PdfOutlineEntry
import com.danvics.hearth.core.PdfPageSize
import com.danvics.hearth.ui.Gutter
import java.io.File

/** The pages as small pictures, the one in view marked; a tap goes there. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PagesSheet(file: File?, version: Int, sizes: List<PdfPageSize>, bitmaps: PageBitmaps, current: Int, onPick: (Int) -> Unit, onDismiss: () -> Unit) {
    ModalBottomSheet(onDismissRequest = onDismiss, modifier = Modifier.testTag("pdf-pages-sheet")) {
        LazyVerticalGrid(
            GridCells.Adaptive(104.dp),
            contentPadding = androidx.compose.foundation.layout.PaddingValues(Gutter),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            itemsIndexed(sizes) { page, size ->
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    var picture by remember(page, version) { mutableStateOf<Bitmap?>(null) }
                    LaunchedEffect(file, version, page) { file?.let { picture = bitmaps.page(it, version, page, THUMB_WIDTH) } }
                    val edge = if (page == current) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outlineVariant
                    Box(
                        Modifier
                            .fillMaxWidth()
                            .aspectRatio((size.width / size.height).toFloat())
                            .background(Color.White)
                            .border(if (page == current) 2.dp else 1.dp, edge)
                            .clickable { onPick(page) }
                            .testTag("pdf-thumb-$page"),
                    ) {
                        picture?.let { Image(it.asImageBitmap(), null, Modifier.matchParentSize(), contentScale = ContentScale.FillBounds) }
                    }
                    Text("${page + 1}", style = MaterialTheme.typography.labelMedium)
                }
            }
        }
    }
}

/** Thumbnails' width in pixels. */
private const val THUMB_WIDTH = 256

/** The outline (bookmarks), indented by depth; a tap goes there. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun OutlineSheet(outline: List<PdfOutlineEntry>, onPick: (PdfOutlineEntry) -> Unit, onDismiss: () -> Unit) {
    ModalBottomSheet(onDismissRequest = onDismiss, modifier = Modifier.testTag("pdf-outline-sheet")) {
        LazyColumn(Modifier.padding(bottom = 24.dp)) {
            itemsIndexed(outline) { i, e ->
                ListItem(
                    headlineContent = { Text(e.title, maxLines = 2, overflow = TextOverflow.Ellipsis) },
                    trailingContent = { e.page?.let { Text("${it.toInt() + 1}", color = MaterialTheme.colorScheme.onSurfaceVariant) } },
                    modifier = Modifier
                        .padding(start = (e.depth.toInt() * 16).dp)
                        .clickable(enabled = e.page != null) { onPick(e) }
                        .testTag("pdf-outline-$i"),
                )
            }
        }
    }
}

/** The search's hits as they are found: page and the words around. */
@Composable
fun HitsPanel(hits: List<PdfHit>, searching: Boolean, current: PdfHit?, onPick: (PdfHit) -> Unit) {
    Surface(tonalElevation = 3.dp, modifier = Modifier.fillMaxWidth().heightIn(max = 240.dp).testTag("pdf-hits")) {
        if (hits.isEmpty() && !searching) {
            Text(stringResource(R.string.pdf_no_hits), Modifier.padding(Gutter), color = MaterialTheme.colorScheme.onSurfaceVariant)
            return@Surface
        }
        LazyColumn {
            itemsIndexed(hits) { i, h ->
                ListItem(
                    overlineContent = { Text(stringResource(R.string.pdf_hit_page, h.page.toInt() + 1)) },
                    headlineContent = { Text(h.context, maxLines = 2, overflow = TextOverflow.Ellipsis) },
                    modifier = Modifier
                        .clickable { onPick(h) }
                        .background(if (h == current) MaterialTheme.colorScheme.secondaryContainer else Color.Transparent)
                        .testTag("pdf-hit-$i"),
                )
            }
        }
    }
}

/** Asks for a page number. */
@Composable
fun PageJumpDialog(count: Int, onGo: (Int) -> Unit, onDismiss: () -> Unit) {
    var text by remember { mutableStateOf("") }
    val n = text.toIntOrNull()?.takeIf { it in 1..count }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.pdf_go_to_page)) },
        text = {
            OutlinedTextField(
                text, { text = it.filter(Char::isDigit) },
                singleLine = true,
                placeholder = { Text("1–$count") },
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                keyboardActions = KeyboardActions(onDone = { n?.let { onGo(it - 1) } }),
                modifier = Modifier.testTag("pdf-jump-field"),
            )
        },
        confirmButton = { TextButton(onClick = { n?.let { onGo(it - 1) } }, enabled = n != null, modifier = Modifier.testTag("pdf-jump-go")) { Text(stringResource(R.string.pdf_go)) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(com.danvics.hearth.shared.R.string.cancel)) } },
    )
}

/** Asks for a text box's words. */
@Composable
fun TextBoxDialog(onPlace: (String) -> Unit, onDismiss: () -> Unit) {
    var text by remember { mutableStateOf("") }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.pdf_text)) },
        text = { OutlinedTextField(text, { text = it }, modifier = Modifier.testTag("pdf-textbox-field")) },
        confirmButton = { TextButton(onClick = { onPlace(text.trim()) }, enabled = text.isNotBlank(), modifier = Modifier.testTag("pdf-textbox-place")) { Text(stringResource(R.string.done)) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(com.danvics.hearth.shared.R.string.cancel)) } },
    )
}

/** Asks for the file's password. */
@Composable
fun PasswordDialog(wrong: Boolean, onOpen: (String) -> Unit, onDismiss: () -> Unit) {
    var text by remember { mutableStateOf("") }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(com.danvics.hearth.shared.R.string.password)) },
        text = {
            OutlinedTextField(
                text, { text = it }, singleLine = true,
                isError = wrong,
                supportingText = if (wrong) ({ Text(stringResource(R.string.pdf_password_wrong)) }) else null,
                visualTransformation = androidx.compose.ui.text.input.PasswordVisualTransformation(),
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
                modifier = Modifier.testTag("pdf-password"),
            )
        },
        confirmButton = { TextButton(onClick = { onOpen(text) }, enabled = text.isNotEmpty()) { Text(stringResource(R.string.pdf_open)) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(com.danvics.hearth.shared.R.string.cancel)) } },
    )
}
