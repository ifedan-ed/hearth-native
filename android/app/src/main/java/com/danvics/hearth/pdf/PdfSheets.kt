package com.danvics.hearth.pdf

import android.graphics.Bitmap
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.itemsIndexed
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.core.PdfHit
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

/**
 * The contents (the PDF's outline) as a tree, as the web's Contents
 * (ui/outline): the top level expanded and the rest folded, a chevron to
 * fold each entry, Expand all and Collapse all, a filter at the top (case
 * and accents ignored) showing each match with its path and its words
 * marked, and the entry being read marked and scrolled to. A tap goes
 * there. The list is lazy, so only the rows on screen are composed,
 * however long the book; the tree's work is OutlineTree's.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun OutlineSheet(tree: OutlineTree, current: Int, onPick: (Int) -> Unit, onDismiss: () -> Unit) {
    var open by remember(tree) { mutableStateOf(tree.firstOpen().let { if (current >= 0) tree.withPath(it, current) else it }) }
    var query by remember { mutableStateOf("") }
    var menu by remember { mutableStateOf(false) }
    val hits = remember(tree, query) { if (query.isBlank()) null else tree.filter(query) }
    val rows = hits?.rows ?: tree.visible(open)
    val list = rememberLazyListState()
    // Opened on the entry being read, a few rows down from the top.
    LaunchedEffect(tree) {
        val k = rows.indexOf(current)
        if (k >= 0) list.scrollToItem((k - 3).coerceAtLeast(0))
    }
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), modifier = Modifier.testTag("pdf-outline-sheet")) {
        Column(Modifier.fillMaxWidth()) {
            Row(Modifier.fillMaxWidth().padding(horizontal = Gutter), verticalAlignment = Alignment.CenterVertically) {
                OutlinedTextField(
                    query, { query = it },
                    placeholder = { Text(stringResource(R.string.pdf_outline_filter)) },
                    leadingIcon = { Icon(painterResource(R.drawable.ic_search), null) },
                    singleLine = true,
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                    modifier = Modifier.weight(1f).testTag("pdf-outline-filter"),
                )
                if (tree.nested && hits == null) {
                    Box {
                        IconButton(onClick = { menu = true }, modifier = Modifier.testTag("pdf-outline-more")) {
                            Icon(painterResource(R.drawable.ic_more), stringResource(R.string.more))
                        }
                        DropdownMenu(menu, { menu = false }) {
                            DropdownMenuItem(text = { Text(stringResource(R.string.pdf_outline_expand_all)) }, onClick = { menu = false; open = tree.allOpen() },
                                modifier = Modifier.testTag("pdf-outline-expand-all"))
                            DropdownMenuItem(text = { Text(stringResource(R.string.pdf_outline_collapse_all)) }, onClick = { menu = false; open = emptySet() },
                                modifier = Modifier.testTag("pdf-outline-collapse-all"))
                        }
                    }
                }
            }
            if (hits != null && hits.count == 0) {
                Text(stringResource(R.string.pdf_outline_none), Modifier.padding(Gutter), color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            LazyColumn(state = list, modifier = Modifier.padding(top = 8.dp, bottom = 24.dp).testTag("pdf-outline-list")) {
                items(rows, key = { it }) { i ->
                    OutlineRow(tree, i, here = i == current, open = i in open, fold = tree.hasKids(i) && hits == null, marks = hits?.marks?.get(i),
                        onFold = { open = if (i in open) open - i else open + i }, onPick = { onPick(i) })
                }
            }
        }
    }
}

/** One entry of the contents: indented by depth, its chevron, its title
 *  (a filter's words marked) and its page; the entry being read in the
 *  accent's soft fill. */
@Composable
private fun OutlineRow(tree: OutlineTree, i: Int, here: Boolean, open: Boolean, fold: Boolean, marks: List<IntRange>?, onFold: () -> Unit, onPick: () -> Unit) {
    val title = tree.titles[i]
    val mark = MaterialTheme.colorScheme.tertiaryContainer
    val text = remember(title, marks, mark) {
        buildAnnotatedString {
            append(title)
            marks?.forEach { addStyle(SpanStyle(background = mark, fontWeight = FontWeight.SemiBold, textDecoration = TextDecoration.Underline), it.first, it.last + 1) }
        }
    }
    val page = tree.pages[i]
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .background(if (here) MaterialTheme.colorScheme.secondaryContainer else Color.Transparent)
            .clickable(enabled = page != null, onClick = onPick)
            .semantics { selected = here }
            .padding(start = (minOf(tree.depth[i], 12) * 16).dp, end = Gutter)
            .testTag("pdf-outline-$i"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (fold) {
            val words = stringResource(if (open) R.string.pdf_outline_collapse else R.string.pdf_outline_expand, title)
            IconButton(onClick = onFold, modifier = Modifier.testTag("pdf-outline-fold-$i")) {
                Icon(painterResource(R.drawable.ic_chevron_right), words, Modifier.rotate(if (open) 90f else 0f))
            }
        } else Spacer(Modifier.size(48.dp))
        Text(text, Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis,
            fontWeight = if (here) FontWeight.SemiBold else null,
            color = if (here) MaterialTheme.colorScheme.onSecondaryContainer else MaterialTheme.colorScheme.onSurface)
        page?.let { Text("${it + 1}", Modifier.padding(start = 8.dp), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall) }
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
