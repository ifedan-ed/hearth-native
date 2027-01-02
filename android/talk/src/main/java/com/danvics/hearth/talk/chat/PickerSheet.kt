package com.danvics.hearth.talk.chat

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridScope
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.PrimaryTabRow
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.model.Comic
import com.danvics.hearth.talk.model.GifItem
import com.danvics.hearth.talk.model.PickerSticker
import com.danvics.hearth.talk.ui.MovingPicture
import com.danvics.hearth.talk.ui.rememberFront
import com.danvics.hearth.talk.ui.talkColours
import kotlinx.coroutines.launch

/**
 * The composer's picker sheet (the web's "GIFs and stickers"; the
 * Telegram-style mockups' 07 to 09): Stickers (the packs' row with Recent
 * first, recent stickers, each pack; search by emoji or word), GIFs
 * (GIPHY's GIFs or stickers, searched as typed; "Powered by GIPHY" as
 * GIPHY requires) and xkcd (Hearth's index by number or words). A tap
 * sends, and the sheet closes.
 */
@Composable
fun PickerSheet(model: PickerModel, close: () -> Unit) {
    val ui by model.ui.collectAsState()
    val c = talkColours
    val scope = rememberCoroutineScope()
    LaunchedEffect(model) { model.load() }
    val send: (suspend () -> Boolean) -> Unit = { work -> scope.launch { if (work()) close() } }
    Column(Modifier.fillMaxWidth().height(520.dp).padding(horizontal = 12.dp).testTag("picker")) {
        val tabs = ui.tabs
        PrimaryTabRow(selectedTabIndex = tabs.indexOf(ui.tab).coerceAtLeast(0), containerColor = c.low) {
            for (t in tabs) {
                Tab(ui.tab == t, onClick = { model.tab(t) }, modifier = Modifier.testTag("picker-tab:${t.name}"), text = {
                    Text(stringResource(when (t) { PickerTab.Stickers -> R.string.stickers; PickerTab.Gifs -> R.string.gifs; PickerTab.Xkcd -> R.string.xkcd }))
                })
            }
        }
        Row(
            Modifier.padding(vertical = 8.dp).fillMaxWidth().clip(RoundedCornerShape(10.dp)).background(c.high).padding(horizontal = 10.dp, vertical = 9.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(painterResource(R.drawable.ic_search), null, Modifier.size(18.dp), tint = c.muted)
            Box(Modifier.padding(start = 8.dp).weight(1f)) {
                if (ui.query.isEmpty()) {
                    Text(stringResource(when (ui.tab) {
                        PickerTab.Stickers -> R.string.search_stickers
                        PickerTab.Gifs -> R.string.search_gifs
                        PickerTab.Xkcd -> R.string.search_xkcd
                    }), color = c.muted, fontSize = 16.sp)
                }
                BasicTextField(ui.query, model::query, singleLine = true, cursorBrush = SolidColor(c.accent),
                    textStyle = MaterialTheme.typography.bodyLarge.copy(color = c.text, fontSize = 16.sp),
                    modifier = Modifier.fillMaxWidth().testTag("picker-search"))
            }
        }
        ui.error?.let { Text(it.ifEmpty { stringResource(com.danvics.hearth.shared.R.string.error_offline) }, color = MaterialTheme.colorScheme.error, fontSize = 13.sp, modifier = Modifier.testTag("picker-error")) }
        when (ui.tab) {
            PickerTab.Stickers -> Stickers(ui, model, send)
            PickerTab.Gifs -> Gifs(ui, model, send)
            PickerTab.Xkcd -> Comics(ui.comics) { comic -> send { model.send(comic) } }
        }
    }
}

@Composable
private fun Stickers(ui: PickerUi, model: PickerModel, send: (suspend () -> Boolean) -> Unit) {
    val p = ui.picker ?: return Box(Modifier.fillMaxWidth().padding(30.dp), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
    val grid = rememberLazyGridState()
    val scope = rememberCoroutineScope()
    val tile: @Composable (PickerSticker) -> Unit = { s ->
        Box(
            Modifier.size(76.dp).clip(RoundedCornerShape(8.dp)).clickable(enabled = !ui.busy) { send { model.send(s) } }
                .semantics { contentDescription = s.emoji.ifEmpty { "Sticker" } }.testTag("picker-sticker:${s.id}"),
        ) { StickerTile(s, model) }
    }
    val found = ui.found
    if (found != null) {
        LazyVerticalGrid(GridCells.Adaptive(76.dp), Modifier.testTag("picker-found")) { items(found, key = { it.id }) { tile(it) } }
        return
    }
    // Where each section starts in the grid, for the packs' row.
    val starts = HashMap<String, Int>()
    var at = 0
    if (p.recent.isNotEmpty()) { starts["recent"] = at; at += 1 + p.recent.size }
    for (pack in p.packs) { starts["pack-${pack.id}"] = at; at += 1 + pack.stickers.size }
    LazyRow(Modifier.padding(bottom = 6.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        if (p.recent.isNotEmpty()) item {
            Box(Modifier.size(36.dp).clickable { scope.launch { grid.animateScrollToItem(starts["recent"] ?: 0) } }.testTag("picker-recent"), contentAlignment = Alignment.Center) {
                Icon(painterResource(R.drawable.ic_clock), stringResource(R.string.recently_used), tint = talkColours.accent)
            }
        }
        items(p.packs, key = { it.id }) { pack ->
            Box(Modifier.size(36.dp).clickable { scope.launch { grid.animateScrollToItem(starts["pack-${pack.id}"] ?: 0) } }
                .semantics { contentDescription = pack.title }.testTag("picker-pack:${pack.id}")) {
                pack.stickers.firstOrNull()?.let { StickerTile(it, model, still = true) }
            }
        }
    }
    LazyVerticalGrid(GridCells.Adaptive(76.dp), state = grid) {
        if (p.recent.isNotEmpty()) {
            section(R.string.recently_used, null)
            items(p.recent, key = { "r" + it.id }) { tile(it) }
        }
        for (pack in p.packs) {
            section(null, pack.title)
            items(pack.stickers, key = { "p${pack.id}" + it.id }) { tile(it) }
        }
    }
}

private fun LazyGridScope.section(res: Int?, title: String?) {
    item(span = { GridItemSpan(maxLineSpan) }) {
        Text(
            (title ?: stringResource(res!!)).uppercase(), fontSize = 12.sp, color = talkColours.muted,
            modifier = Modifier.padding(top = 8.dp, bottom = 4.dp),
        )
    }
}

/** A sticker's picture in the picker (moving ones play). */
@Composable
private fun StickerTile(s: PickerSticker, model: PickerModel, still: Boolean = !s.animated) {
    val front = rememberFront()
    MovingPicture("sticker-${s.id}-$still", Modifier.size(76.dp), { model.picture(s, still, front) })
}

@Composable
private fun Gifs(ui: PickerUi, model: PickerModel, send: (suspend () -> Boolean) -> Unit) {
    val c = talkColours
    Row(Modifier.padding(bottom = 6.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        for ((on, label) in listOf(false to R.string.gifs, true to R.string.stickers)) {
            Text(
                stringResource(label), fontSize = 14.sp, color = if (ui.gifStickers == on) c.onAccentFill else c.text,
                modifier = Modifier.clip(RoundedCornerShape(16.dp)).background(if (ui.gifStickers == on) c.accentFill else c.high)
                    .clickable { model.gifStickers(on) }.padding(horizontal = 12.dp, vertical = 6.dp).testTag("picker-gifkind:$on"),
            )
        }
    }
    val front = rememberFront()
    val gifs = ui.gifs ?: return Box(Modifier.fillMaxWidth().padding(30.dp), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
    LazyVerticalGrid(GridCells.Adaptive(110.dp), verticalArrangement = Arrangement.spacedBy(6.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        items(gifs, key = { it.id }) { g: GifItem ->
            Box(
                Modifier.height(96.dp).clip(RoundedCornerShape(8.dp)).clickable(enabled = !ui.busy) { send { model.send(g) } }
                    .semantics { contentDescription = g.title.ifEmpty { "GIF" } }.testTag("picker-gif:${g.id}"),
            ) { MovingPicture("gif-${g.id}", Modifier.fillMaxWidth().height(96.dp), { model.gifPicture(g.preview, front) }, fill = true) }
        }
        item(span = { GridItemSpan(maxLineSpan) }) {
            Text(stringResource(R.string.powered_by_giphy), fontSize = 11.sp, color = c.muted, modifier = Modifier.padding(8.dp))
        }
    }
}

@Composable
private fun Comics(comics: List<Comic>, onPick: (Comic) -> Unit) {
    val c = talkColours
    Column {
        for (comic in comics) {
            Row(Modifier.fillMaxWidth().clickable { onPick(comic) }.padding(vertical = 12.dp).testTag("picker-comic:${comic.num}")) {
                Text("#${comic.num}", color = c.muted, fontSize = 15.sp, modifier = Modifier.padding(end = 12.dp))
                Text(comic.title, color = c.text, fontSize = 16.sp)
            }
            HorizontalDivider(color = c.divider)
        }
    }
}
