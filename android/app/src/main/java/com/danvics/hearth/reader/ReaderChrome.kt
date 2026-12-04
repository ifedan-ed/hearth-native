package com.danvics.hearth.reader

import com.danvics.hearth.shared.R as SharedR
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.aloud.AloudState
import com.danvics.hearth.core.BookTocEntry

/** The reader's bar: back, the title, Contents, Aa and Read aloud;
 *  always shown, as the web's (the pages are laid out below it). */
@Composable
fun ReaderBar(
    title: String,
    onBack: () -> Unit,
    onContents: () -> Unit,
    onLook: () -> Unit,
    onAloud: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Box(modifier) {
        Surface(color = MaterialTheme.colorScheme.surfaceContainer, modifier = Modifier.fillMaxWidth().testTag("reader-bar")) {
            Row(Modifier.statusBarsPadding().heightIn(min = 56.dp).padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                IconButton(onClick = onBack, modifier = Modifier.testTag("reader-back")) {
                    Icon(painterResource(R.drawable.ic_arrow_back), stringResource(SharedR.string.back))
                }
                Text(
                    title, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f).padding(horizontal = 4.dp).testTag("reader-title"),
                )
                IconButton(onClick = onContents, modifier = Modifier.testTag("reader-contents")) {
                    Icon(painterResource(R.drawable.ic_contents), stringResource(R.string.contents))
                }
                IconButton(onClick = onLook, modifier = Modifier.testTag("reader-look")) {
                    Icon(painterResource(R.drawable.ic_text_size), stringResource(R.string.text_size))
                }
                IconButton(onClick = onAloud, modifier = Modifier.testTag("reader-aloud")) {
                    Icon(painterResource(R.drawable.ic_read_aloud), stringResource(R.string.read_aloud))
                }
            }
        }
    }
}

/**
 * The reader's foot: while read aloud runs, its controls (the piece
 * before, play or pause, the piece after, stop); otherwise, with the bar,
 * the chapter and how far through the book.
 */
@Composable
fun ReaderFoot(
    shown: Boolean,
    chapter: String,
    percent: Int,
    aloud: AloudState?,
    onPrevious: () -> Unit,
    onToggle: () -> Unit,
    onNext: () -> Unit,
    onStop: () -> Unit,
    modifier: Modifier = Modifier,
) = Box(modifier) {
    if (aloud != null && !aloud.ended) {
        Surface(color = MaterialTheme.colorScheme.surfaceContainer, modifier = Modifier.fillMaxWidth().testTag("aloud-bar")) {
            Row(
                Modifier.navigationBarsPadding().heightIn(min = 64.dp).padding(horizontal = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceEvenly,
            ) {
                IconButton(onClick = onPrevious, modifier = Modifier.testTag("aloud-previous")) {
                    Icon(painterResource(R.drawable.ic_previous), stringResource(R.string.previous_sentence))
                }
                FilledIconButton(onClick = onToggle, modifier = Modifier.size(56.dp).testTag("aloud-toggle")) {
                    Icon(
                        painterResource(if (aloud.playing) R.drawable.ic_pause else R.drawable.ic_play),
                        stringResource(if (aloud.playing) R.string.pause else R.string.play),
                    )
                }
                IconButton(onClick = onNext, modifier = Modifier.testTag("aloud-next")) {
                    Icon(painterResource(R.drawable.ic_next), stringResource(R.string.next_sentence))
                }
                IconButton(onClick = onStop, modifier = Modifier.testTag("aloud-stop")) {
                    Icon(painterResource(R.drawable.ic_close), stringResource(R.string.stop))
                }
            }
        }
        return@Box
    }
    AnimatedVisibility(shown, enter = fadeIn(), exit = fadeOut()) {
        Surface(color = MaterialTheme.colorScheme.surfaceContainer, modifier = Modifier.fillMaxWidth().testTag("reader-foot")) {
            Row(Modifier.navigationBarsPadding().heightIn(min = 44.dp).padding(horizontal = 16.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(chapter, style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                Text(stringResource(R.string.percent_read, percent), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
    }
}

/** Contents: the book's table of contents, the chapter shown in bold. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ContentsSheet(toc: List<BookTocEntry>, current: Long?, onPick: (BookTocEntry) -> Unit, onDismiss: () -> Unit) {
    val sheet = rememberModalBottomSheetState()
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = sheet, containerColor = MaterialTheme.colorScheme.surfaceContainer) {
        Text(stringResource(R.string.contents), style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp))
        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
        LazyColumn(Modifier.navigationBarsPadding().testTag("contents")) {
            itemsIndexed(toc) { i, e ->
                val here = e.chapter == current && toc.indexOfFirst { it.chapter == current } == i
                Text(
                    e.title,
                    style = MaterialTheme.typography.bodyLarge,
                    fontWeight = if (here) FontWeight.SemiBold else FontWeight.Normal,
                    color = if (here) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface,
                    modifier = Modifier
                        .fillMaxWidth()
                        .semantics { selected = here }
                        .clickable { onPick(e) }
                        .padding(start = 16.dp + 16.dp * e.depth.toInt(), end = 16.dp, top = 14.dp, bottom = 14.dp)
                        .testTag("toc:${e.title}"),
                )
            }
        }
    }
}

/** Aa: the theme (as the system, light, sepia, dark) and the text size. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LookSheet(look: ReaderLook, onLook: (ReaderLook) -> Unit, onDismiss: () -> Unit) {
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = sheet, containerColor = MaterialTheme.colorScheme.surfaceContainer) {
        Column(Modifier.navigationBarsPadding().padding(horizontal = 16.dp).padding(bottom = 16.dp).testTag("look")) {
            Text(stringResource(R.string.text_size), style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(vertical = 8.dp))
            Row(verticalAlignment = Alignment.CenterVertically) {
                OutlinedButton(onClick = { onLook(look.smaller()) }, enabled = look.size > ReaderLook.MIN, modifier = Modifier.weight(1f).testTag("look-smaller")) {
                    Text("A", style = MaterialTheme.typography.bodyMedium)
                }
                Text("${(look.size * 100).toInt()}%", style = MaterialTheme.typography.bodyLarge, modifier = Modifier.padding(horizontal = 16.dp).width(56.dp))
                OutlinedButton(onClick = { onLook(look.bigger()) }, enabled = look.size < ReaderLook.MAX, modifier = Modifier.weight(1f).testTag("look-bigger")) {
                    Text("A", style = MaterialTheme.typography.titleLarge)
                }
            }
            // None chosen: the page follows the system's light or dark.
            val themes = listOf(ReaderLook.LIGHT to R.string.theme_light, ReaderLook.SEPIA to R.string.theme_sepia, ReaderLook.DARK to R.string.theme_dark)
            SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth().padding(top = 16.dp)) {
                themes.forEachIndexed { i, (t, label) ->
                    SegmentedButton(
                        selected = look.theme == t,
                        // The theme chosen again goes back to following the system.
                        onClick = { onLook(look.copy(theme = if (look.theme == t) ReaderLook.AUTO else t)) },
                        shape = SegmentedButtonDefaults.itemShape(i, themes.size),
                        modifier = Modifier.testTag("theme:$t"),
                        icon = {},
                    ) { Text(stringResource(label)) }
                }
            }
            val layouts = listOf(true to R.string.layout_scroll, false to R.string.layout_pages)
            SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth().padding(top = 12.dp)) {
                layouts.forEachIndexed { i, (scroll, label) ->
                    SegmentedButton(
                        selected = look.scroll == scroll,
                        onClick = { onLook(look.copy(scroll = scroll)) },
                        shape = SegmentedButtonDefaults.itemShape(i, layouts.size),
                        modifier = Modifier.testTag(if (scroll) "layout:scroll" else "layout:pages"),
                        icon = {},
                    ) { Text(stringResource(label)) }
                }
            }
        }
    }
}
