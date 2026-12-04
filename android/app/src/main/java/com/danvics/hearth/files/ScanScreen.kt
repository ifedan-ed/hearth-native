package com.danvics.hearth.files

import com.danvics.hearth.shared.R as SharedR
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.itemsIndexed
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.danvics.hearth.R
import com.danvics.hearth.notes.ActionSheet
import com.danvics.hearth.ui.NavRow
import com.danvics.hearth.ui.Pictures
import com.danvics.hearth.ui.hearthColours
import kotlin.math.roundToInt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * A scan's one screen after the scanner (Maintainer: "make scan, arrange,
 * save as PDF obvious"): the pages' grid on top, to reorder by dragging
 * (a long press lifts a page), and a tap on a page for Rotate, Crop and
 * Delete; Add pages scans more onto the end. Under the grid the save:
 * the name (selected for typing over), PDF (chosen) or pictures, and the
 * folder (the last one scans went to, or [initialFolder]); Save in the
 * bar.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ScanSaveDialog(model: FilesModel, scan: Scan, initialFolder: String, onDone: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val arrange = remember { ScanPages() }
    // The grid's copy of the pages: ScanPages is plain, the screen redraws
    // from this after each change.
    var pages by remember { mutableStateOf(arrange.pages) }
    fun changed() { pages = arrange.pages }
    val first = remember { Scans.defaultName() }
    var name by remember { mutableStateOf(TextFieldValue(first, TextRange(0, first.length))) }
    var format by remember { mutableStateOf(ScanFormat.Pdf) }
    var folder by remember { mutableStateOf(Scans.lastFolder(context, initialFolder)) }
    var picking by remember { mutableStateOf(false) }
    var tools by remember { mutableStateOf<Long?>(null) }
    var cropping by remember { mutableStateOf<Long?>(null) }
    LaunchedEffect(scan) {
        arrange.add(Scans.keep(context, scan))
        changed()
    }
    val more = rememberScanner(
        onScanned = { s -> scope.launch { arrange.add(Scans.keep(context, s)); changed() } },
        onFailed = {},
    )
    val close = {
        Scans.forget(context)
        onDone()
    }

    Dialog(onDismissRequest = close, properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        Surface(Modifier.fillMaxSize().testTag("scan-screen"), color = MaterialTheme.colorScheme.background) {
            Column(Modifier.fillMaxSize().statusBarsPadding()) {
                val bg = MaterialTheme.colorScheme.background
                TopAppBar(
                    title = { Text(stringResource(R.string.save_scan)) },
                    navigationIcon = {
                        IconButton(onClick = close, modifier = Modifier.testTag("scan-close")) {
                            Icon(painterResource(R.drawable.ic_close), stringResource(SharedR.string.cancel))
                        }
                    },
                    actions = {
                        TextButton(
                            enabled = pages.isNotEmpty(),
                            onClick = {
                                val n = name.text
                                val f = format
                                val dir = folder
                                val arranged = pages
                                val app = context.applicationContext
                                model.background { Scans.save(app, model, arranged, n, f, dir) }
                                onDone()
                            },
                            modifier = Modifier.testTag("scan-save"),
                        ) { Text(stringResource(R.string.save)) }
                    },
                    colors = TopAppBarDefaults.topAppBarColors(containerColor = bg, scrolledContainerColor = bg),
                )
                PageGrid(
                    pages = pages,
                    onMove = { from, to -> arrange.move(from, to); changed() },
                    onTap = { tools = it },
                    onAdd = more,
                    modifier = Modifier.weight(1f),
                ) {
                    SaveForm(name, { name = it }, format, { format = it }, folder, onChange = { picking = true })
                }
            }
        }
        tools?.let { id ->
            val index = arrange.indexOf(id)
            ActionSheet("scan-page-sheet", onDismiss = { tools = null }, head = {
                Text(stringResource(R.string.page_n, index + 1), style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(horizontal = 16.dp, vertical = 12.dp))
            }) {
                NavRow(R.drawable.ic_rotate, stringResource(R.string.rotate), "scan-rotate") { arrange.turn(id); changed() }
                NavRow(R.drawable.ic_crop, stringResource(R.string.crop), "scan-crop") { tools = null; cropping = id }
                NavRow(R.drawable.ic_delete, stringResource(R.string.delete), "scan-delete") { tools = null; arrange.delete(id); changed() }
            }
        }
        cropping?.let { id ->
            pages.firstOrNull { it.id == id }?.let { page ->
                CropScreen(page, onDone = { crop -> if (crop != null) { arrange.crop(id, crop); changed() }; cropping = null })
            }
        }
        if (picking) {
            FolderPicker(model.core, R.string.folder, R.string.save, null, onPick = { folder = it; picking = false }, onDismiss = { picking = false })
        }
    }
}

/**
 * The pages, numbered, in a grid that fits the width, with Add pages at
 * the end and [form] under them (one scroll). A long press lifts a page;
 * dragging it over another moves it there. Screen readers move a page
 * with its actions (Move earlier, Move later).
 */
@Composable
private fun PageGrid(
    pages: List<ScanPage>,
    onMove: (Int, Int) -> Unit,
    onTap: (Long) -> Unit,
    onAdd: () -> Unit,
    modifier: Modifier,
    form: @Composable () -> Unit,
) {
    val grid = rememberLazyGridState()
    // The page being dragged and how far it is from where it was laid out.
    var dragged by remember { mutableStateOf<Long?>(null) }
    var drift by remember { mutableStateOf(Offset.Zero) }
    val earlier = stringResource(R.string.move_earlier)
    val later = stringResource(R.string.move_later)
    // The gesture reads the latest pages: keyed on them it would start
    // again at each move, ending a drag after its first step.
    val current by rememberUpdatedState(pages)
    val move by rememberUpdatedState(onMove)
    LazyVerticalGrid(
        GridCells.Adaptive(104.dp),
        modifier.fillMaxWidth().testTag("scan-grid").pointerInput(Unit) {
            // The place a move put the page in, until the grid is laid out
            // with it there: the finger can move again before the next
            // frame, and the old layout and page list would then measure
            // the next move from where the page no longer is.
            var settling: Int? = null
            detectDragGesturesAfterLongPress(
                onDragStart = { at ->
                    val hit = grid.layoutInfo.visibleItemsInfo.firstOrNull { item ->
                        at.x.toInt() in item.offset.x until item.offset.x + item.size.width &&
                            at.y.toInt() in item.offset.y until item.offset.y + item.size.height
                    }
                    dragged = (hit?.key as? Long)
                    drift = Offset.Zero
                },
                onDrag = { change, by ->
                    change.consume()
                    val id = dragged ?: return@detectDragGesturesAfterLongPress
                    drift += by
                    val from = current.indexOfFirst { it.id == id }
                    val me = grid.layoutInfo.visibleItemsInfo.firstOrNull { it.key == id } ?: return@detectDragGesturesAfterLongPress
                    settling?.let { place ->
                        if (me.index != place || from != place) return@detectDragGesturesAfterLongPress
                        settling = null
                    }
                    val centre = Offset(me.offset.x + me.size.width / 2f, me.offset.y + me.size.height / 2f) + drift
                    val over = grid.layoutInfo.visibleItemsInfo.firstOrNull { item ->
                        item.key is Long && item.key != id &&
                            centre.x.toInt() in item.offset.x until item.offset.x + item.size.width &&
                            centre.y.toInt() in item.offset.y until item.offset.y + item.size.height
                    } ?: return@detectDragGesturesAfterLongPress
                    val to = current.indexOfFirst { it.id == over.key }
                    if (from >= 0 && to >= 0) {
                        // The page now lies where it is drawn: the drift
                        // starts again from its new place.
                        drift += Offset((me.offset.x - over.offset.x).toFloat(), (me.offset.y - over.offset.y).toFloat())
                        move(from, to)
                        settling = to
                    }
                },
                onDragEnd = { dragged = null; drift = Offset.Zero; settling = null },
                onDragCancel = { dragged = null; drift = Offset.Zero; settling = null },
            )
        },
        state = grid,
        contentPadding = PaddingValues(16.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        itemsIndexed(pages, key = { _, p -> p.id }) { i, page ->
            val lifted = dragged == page.id
            PageCell(
                page, i + 1, lifted,
                Modifier
                    .then(if (lifted) Modifier.offset { IntOffset(drift.x.roundToInt(), drift.y.roundToInt()) }.graphicsLayer { scaleX = 1.06f; scaleY = 1.06f; shadowElevation = 12f } else Modifier.animateItem())
                    .semantics {
                        customActions = listOfNotNull(
                            CustomAccessibilityAction(earlier) { onMove(i, i - 1); true }.takeIf { i > 0 },
                            CustomAccessibilityAction(later) { onMove(i, i + 1); true }.takeIf { i < pages.size - 1 },
                        )
                    }
                    .clickable { onTap(page.id) },
            )
        }
        item(key = "add") { AddCell(onAdd) }
        item(key = "form", span = { GridItemSpan(maxLineSpan) }) { form() }
    }
}

/** A page: its picture as arranged on a white card, its number under it. */
@Composable
private fun PageCell(page: ScanPage, number: Int, lifted: Boolean, modifier: Modifier) {
    Column(modifier.testTag("scan-page:$number"), horizontalAlignment = Alignment.CenterHorizontally) {
        Box(
            Modifier.fillMaxWidth().aspectRatio(0.75f).clip(RoundedCornerShape(8.dp)).background(hearthColours.fill)
                .border(if (lifted) 2.dp else 0.5.dp, if (lifted) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(8.dp))
                .testTag("scan-file:${page.file.name}"),
            contentAlignment = Alignment.Center,
        ) {
            val picture = arrangedThumb(page, 320)
            if (picture != null) Image(picture, null, Modifier.fillMaxSize().padding(4.dp).testTag("scan-id:${page.id}"), contentScale = ContentScale.Fit)
        }
        Text("$number", style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(top = 4.dp))
    }
}

/** Add pages: the scanner again, its pages onto the end. */
@Composable
private fun AddCell(onAdd: () -> Unit) {
    Column(horizontalAlignment = Alignment.CenterHorizontally) {
        Box(
            Modifier.fillMaxWidth().aspectRatio(0.75f).clip(RoundedCornerShape(8.dp))
                .border(1.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(8.dp))
                .clickable(onClick = onAdd).testTag("scan-add"),
            contentAlignment = Alignment.Center,
        ) {
            Icon(painterResource(R.drawable.ic_add), stringResource(R.string.add_pages), Modifier.size(28.dp), tint = MaterialTheme.colorScheme.primary)
        }
        Text(stringResource(R.string.add_pages), style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.primary, modifier = Modifier.padding(top = 4.dp))
    }
}

/** The save's fields: name, PDF or pictures, folder. */
@Composable
private fun SaveForm(
    name: TextFieldValue,
    onName: (TextFieldValue) -> Unit,
    format: ScanFormat,
    onFormat: (ScanFormat) -> Unit,
    folder: String,
    onChange: () -> Unit,
) {
    Column(Modifier.fillMaxWidth().padding(top = 8.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        OutlinedTextField(
            name, onName, singleLine = true, label = { Text(stringResource(R.string.name)) },
            shape = MaterialTheme.shapes.medium,
            modifier = Modifier.fillMaxWidth().testTag("scan-name"),
        )
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            for (f in ScanFormat.entries) {
                FilterChip(
                    selected = format == f, onClick = { onFormat(f) },
                    label = { Text(stringResource(if (f == ScanFormat.Pdf) R.string.as_pdf else R.string.as_pictures)) },
                    modifier = Modifier.testTag("scan-format:${f.name}"),
                )
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(painterResource(R.drawable.ic_folder), null, Modifier.size(24.dp), tint = hearthColours.folder)
            Text(
                if (folder == FilesModel.ROOT) stringResource(R.string.my_files) else folder.substringAfterLast('/'),
                style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f).padding(start = 12.dp).testTag("scan-folder"),
            )
            TextButton(onClick = onChange, modifier = Modifier.testTag("scan-change-folder")) { Text(stringResource(R.string.change)) }
        }
    }
}

/** A page's picture as arranged, about [width] pixels across, made off
 *  the main thread (null until made). */
@Composable
private fun arrangedThumb(page: ScanPage, width: Int): ImageBitmap? {
    val made by produceState<ImageBitmap?>(null, page) {
        value = withContext(Dispatchers.IO) {
            Pictures.decode(page.file.path, width)?.let { Scans.arranged(it, page).asImageBitmap() }
        }
    }
    return made
}

/**
 * Crop: the page as turned, the part kept inside a frame whose corners
 * drag; outside it dimmed. Done keeps it, the close button does not.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun CropScreen(page: ScanPage, onDone: (Crop?) -> Unit) {
    var crop by remember(page.id) { mutableStateOf(page.crop) }
    val whole = remember(page) { page.copy(crop = Crop()) }
    BackHandler { onDone(null) }
    Dialog(onDismissRequest = { onDone(null) }, properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        Surface(Modifier.fillMaxSize().testTag("scan-crop-screen"), color = Color.Black) {
            Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding()) {
                TopAppBar(
                    title = { Text(stringResource(R.string.crop), color = Color.White) },
                    navigationIcon = {
                        IconButton(onClick = { onDone(null) }) { Icon(painterResource(R.drawable.ic_close), stringResource(SharedR.string.cancel), tint = Color.White) }
                    },
                    actions = { TextButton(onClick = { onDone(crop) }, modifier = Modifier.testTag("scan-crop-done")) { Text(stringResource(R.string.done)) } },
                    colors = TopAppBarDefaults.topAppBarColors(containerColor = Color.Black),
                )
                val picture = arrangedThumb(whole, 1600)
                BoxWithConstraints(Modifier.weight(1f).fillMaxWidth().padding(24.dp), contentAlignment = Alignment.Center) {
                    val p = picture ?: return@BoxWithConstraints
                    val ratio = p.width.toFloat() / p.height
                    val fits = maxWidth / maxHeight > ratio
                    val w = if (fits) maxHeight * ratio else maxWidth
                    val h = if (fits) maxHeight else maxWidth / ratio
                    val px = with(LocalDensity.current) { Offset(w.toPx(), h.toPx()) }
                    Box(Modifier.size(w, h)) {
                        Image(p, null, Modifier.fillMaxSize())
                        CropFrame(crop, px, onCrop = { crop = it })
                    }
                }
            }
        }
    }
}

/** The crop's frame over a picture [size] pixels big: dim outside, a
 *  white edge, a handle at each corner that drags that corner. */
@Composable
private fun CropFrame(crop: Crop, size: Offset, onCrop: (Crop) -> Unit) {
    val density = LocalDensity.current
    val shade = Color.Black.copy(alpha = 0.55f)
    with(density) {
        val l = (crop.left * size.x).toDp()
        val t = (crop.top * size.y).toDp()
        val r = (crop.right * size.x).toDp()
        val b = (crop.bottom * size.y).toDp()
        val fullW = size.x.toDp()
        val fullH = size.y.toDp()
        Box(Modifier.size(fullW, t).background(shade))
        Box(Modifier.offset(0.dp, b).size(fullW, fullH - b).background(shade))
        Box(Modifier.offset(0.dp, t).size(l, b - t).background(shade))
        Box(Modifier.offset(r, t).size(fullW - r, b - t).background(shade))
        Box(Modifier.offset(l, t).size(r - l, b - t).border(2.dp, Color.White))
        // The corners: which edges each one moves.
        val corners = listOf(
            Triple("tl", Offset(crop.left, crop.top), { c: Crop, dx: Float, dy: Float -> c.copy(left = c.left + dx, top = c.top + dy) }),
            Triple("tr", Offset(crop.right, crop.top), { c: Crop, dx: Float, dy: Float -> c.copy(right = c.right + dx, top = c.top + dy) }),
            Triple("bl", Offset(crop.left, crop.bottom), { c: Crop, dx: Float, dy: Float -> c.copy(left = c.left + dx, bottom = c.bottom + dy) }),
            Triple("br", Offset(crop.right, crop.bottom), { c: Crop, dx: Float, dy: Float -> c.copy(right = c.right + dx, bottom = c.bottom + dy) }),
        )
        val handle = 28.dp
        for ((tag, at, move) in corners) {
            var current by remember { mutableStateOf(crop) }
            current = crop
            Box(
                Modifier.offset((at.x * size.x).toDp() - handle / 2, (at.y * size.y).toDp() - handle / 2).size(handle)
                    .testTag("scan-crop:$tag")
                    .pointerInput(size) {
                        detectDragGestures { change, by ->
                            change.consume()
                            current = move(current, by.x / size.x, by.y / size.y).clamped()
                            onCrop(current)
                        }
                    },
                contentAlignment = Alignment.Center,
            ) {
                Box(Modifier.size(16.dp).background(Color.White, CircleShape))
            }
        }
    }
}
