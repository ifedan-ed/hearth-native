package com.danvics.hearth.files

import androidx.activity.compose.BackHandler
import androidx.activity.compose.ReportDrawnWhen
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.VerticalDivider
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.app.Timings
import com.danvics.hearth.core.FileEntry
import com.danvics.hearth.ui.favouriteColour

/**
 * Files: the folder list, and a file's details (beside the list when
 * [wide], over it on a phone). [accountButton] is the top bar's way to
 * Settings.
 */
@Composable
fun FilesScreen(model: FilesModel, wide: Boolean, accountButton: @Composable () -> Unit) {
    BackHandler(enabled = model.canGoBack(wide)) { model.back(wide) }
    val selected = model.selected
    if (!wide && selected != null) {
        EntryPage(selected, onBack = { model.back(wide = false) })
        return
    }
    val path = model.current
    Row(Modifier.fillMaxSize()) {
        Box(Modifier.weight(1f)) { FolderPane(model, path, wide, accountButton) }
        if (wide) {
            VerticalDivider()
            // The pane has no bar of its own: it keeps clear of the status bar.
            Box(Modifier.weight(1f).fillMaxHeight().statusBarsPadding()) {
                if (selected != null) EntryDetails(selected) else FolderSummary(model.rows(path))
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun FolderPane(model: FilesModel, path: String, wide: Boolean, accountButton: @Composable () -> Unit) {
    val rows = model.rows(path)
    val saved = rememberSaveableStateHolder()
    val snackbar = remember { SnackbarHostState() }
    // Refresh on open: the cache is drawn already, Hearth's answer follows.
    LaunchedEffect(path) { model.refresh(path) }
    LaunchedEffect(model) { model.messages.collect { snackbar.showSnackbar(it) } }
    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(if (path == FilesModel.ROOT) stringResource(R.string.files) else path.substringAfterLast('/'), maxLines = 1, overflow = TextOverflow.Ellipsis) },
                navigationIcon = {
                    if (model.stack.size > 1) {
                        IconButton(onClick = { model.back(wide) }) {
                            Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.back))
                        }
                    }
                },
                actions = {
                    if (model.offline) {
                        Icon(
                            painterResource(R.drawable.ic_offline), stringResource(R.string.offline),
                            Modifier.padding(horizontal = 12.dp).testTag("offline"),
                            tint = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    accountButton()
                },
            )
        },
        snackbarHost = { SnackbarHost(snackbar) },
    ) { padding ->
        PullToRefreshBox(
            isRefreshing = rows.refreshing,
            onRefresh = { model.refresh(path) },
            modifier = Modifier.padding(padding).fillMaxSize(),
        ) {
            saved.SaveableStateProvider(path) { FolderContent(model, rows, wide) }
        }
    }
    // The cold start's end (am start's "Fully drawn"): rows on screen, or a
    // folder known to be empty.
    ReportDrawnWhen { rows.count > 0 || rows.listed }
}

@Composable
private fun FolderList(rows: FolderRows, selected: FileEntry?, onOpen: (FileEntry) -> Unit) {
    val state = rememberLazyListState()
    // Plain memory, not state: it is written while drawing.
    val drawn = remember(rows.path) { booleanArrayOf(false) }
    LazyColumn(
        state = state,
        modifier = Modifier
            .fillMaxSize()
            .testTag("folder-list")
            .drawWithContent {
                drawContent()
                // The first frame with rows ends the span opened by the tap.
                if (!drawn[0] && rows.count > 0) {
                    drawn[0] = true
                    Timings.mark("start-first-rows")
                    Timings.end(FilesModel.firstRowsSpan(rows.path))
                }
            },
    ) {
        // No keys: a key per row would read every row near the screen from
        // the core; without them only the rows drawn are read.
        items(count = rows.count) { i ->
            val e = rows.row(i)
            if (e != null) EntryRow(e, e.id == selected?.id, onOpen)
        }
    }
}

@Composable
private fun EntryRow(e: FileEntry, selected: Boolean, onOpen: (FileEntry) -> Unit) {
    val detail = if (e.isDir) EntryText.date(e.mtimeMs) else "${EntryText.size(e.size)} · ${EntryText.date(e.mtimeMs)}"
    ListItem(
        modifier = Modifier.clickable { onOpen(e) }.testTag("row:${e.name}"),
        headlineContent = { Text(e.name, maxLines = 1, overflow = TextOverflow.MiddleEllipsis) },
        supportingContent = { Text(detail, maxLines = 1) },
        leadingContent = {
            Icon(
                painterResource(FileKind.icon(e)), null,
                tint = if (e.isDir) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
            )
        },
        trailingContent = if (e.favourite) {
            { Icon(painterResource(R.drawable.ic_star), stringResource(R.string.favourite), Modifier.size(18.dp), tint = favouriteColour()) }
        } else {
            null
        },
        colors = if (selected) ListItemDefaults.colors(containerColor = MaterialTheme.colorScheme.secondaryContainer) else ListItemDefaults.colors(),
    )
}

/**
 * One folder's content. Only this changes when another folder opens (the
 * bar and the pull-to-refresh around it stay), and each folder keeps its
 * own scroll position while it is on the stack.
 */
@Composable
private fun FolderContent(model: FilesModel, rows: FolderRows, wide: Boolean) {
    when {
        rows.count > 0 -> FolderList(rows, model.selected?.takeIf { wide }, onOpen = model::open)
        rows.listed -> Label(R.drawable.ic_folder, stringResource(R.string.empty_folder))
        model.offline -> Label(R.drawable.ic_offline, stringResource(R.string.offline))
    }
}

/** A centred icon and label (and a second line): an empty or offline
 *  folder, a folder's summary. */
@Composable
private fun Label(icon: Int, text: String, second: String? = null) {
    Column(
        Modifier.fillMaxSize().padding(24.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Icon(painterResource(icon), null, Modifier.size(40.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.height(8.dp))
        Text(text, style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurfaceVariant, textAlign = TextAlign.Center)
        if (second != null) {
            Text(second, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, textAlign = TextAlign.Center)
        }
    }
}

/** The details pane's content when no file is selected: the folder itself. */
@Composable
private fun FolderSummary(rows: FolderRows) {
    if (!rows.listed && rows.count == 0) return
    val name = if (rows.path == FilesModel.ROOT) stringResource(R.string.files) else rows.path.substringAfterLast('/')
    Label(R.drawable.ic_folder, name, pluralStringResource(R.plurals.items, rows.count, rows.count))
}

/** A file's details as a page of its own (phones). */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun EntryPage(e: FileEntry, onBack: () -> Unit) {
    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(e.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.back)) } },
            )
        },
    ) { padding -> Box(Modifier.padding(padding)) { EntryDetails(e) } }
}

/** A file's name, kind, size, date and sharing. */
@Composable
fun EntryDetails(e: FileEntry) {
    Column(Modifier.fillMaxWidth().padding(vertical = 16.dp).testTag("details")) {
        Row(Modifier.padding(horizontal = 16.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(painterResource(FileKind.icon(e)), null, Modifier.size(40.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
            Spacer(Modifier.width(16.dp))
            Text(e.name, style = MaterialTheme.typography.titleLarge)
        }
        Spacer(Modifier.height(8.dp))
        Fact(R.string.type, if (e.isDir) stringResource(R.string.folder) else e.mime)
        if (!e.isDir) Fact(R.string.size, EntryText.size(e.size))
        Fact(R.string.modified, EntryText.date(e.mtimeMs))
        when (e.shared) {
            "people" -> Fact(R.string.shared, stringResource(R.string.shared_people))
            "public" -> Fact(R.string.shared, stringResource(R.string.shared_public))
        }
    }
}

@Composable
private fun Fact(label: Int, value: String) {
    ListItem(
        overlineContent = { Text(stringResource(label)) },
        headlineContent = { Text(value) },
    )
    HorizontalDivider(Modifier.padding(horizontal = 16.dp))
}
