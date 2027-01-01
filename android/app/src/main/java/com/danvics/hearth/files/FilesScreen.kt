package com.danvics.hearth.files

import com.danvics.hearth.shared.R as SharedR
import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import android.provider.DocumentsContract
import androidx.activity.compose.BackHandler
import androidx.activity.compose.ReportDrawnWhen
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.relocation.bringIntoViewRequester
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
import androidx.compose.material3.Badge
import androidx.compose.material3.BadgedBox
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExtendedFloatingActionButton
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationDrawerItem
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.PrimaryTabRow
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.VerticalDivider
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.foundation.background
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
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
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.ListEntry
import com.danvics.hearth.core.OnDevice
import com.danvics.hearth.provider.HearthDocumentsProvider

/** What Files shows over its list: one of the screens an action opens. */
private sealed interface Over {
    data class Rename(val e: FileEntry) : Over
    data class MoveTo(val e: FileEntry) : Over
    data class CopyTo(val e: FileEntry) : Over
    data class Delete(val e: FileEntry) : Over
}

/**
 * How Files is laid out in the room it has (the shell measures it).
 * A phone has none of the three. A screen 600 dp wide beside the
 * shell's rail has only [ownNew]: its list keeps the whole width, as
 * three columns there left it a few letters (Play's 7-inch screenshots,
 * 2026-12-03).
 */
data class FilesLayout(
    /** Files' own New button (the shell has none: tablets). */
    val ownNew: Boolean,
    /** The places as a column beside the list; else chips above it. */
    val placesColumn: Boolean,
    /** A file's details beside the list; else a page over it. */
    val detailsPane: Boolean,
) {
    companion object {
        val Phone = FilesLayout(ownNew = false, placesColumn = false, detailsPane = false)
    }
}

/**
 * Files: the places, the list of the one shown (a folder, a list, Offline,
 * a search), a file's details (beside the list or over it), item sheets
 * and their dialogs, the sharing screen and the transfers, arranged as
 * [layout] says. On tablets its own New button offers [newActions];
 * phones have the shell's round New button instead. Files opened are
 * handed to Android by [CollectOpenings], which the shell runs.
 */
@Composable
fun FilesScreen(
    model: FilesModel,
    transfers: TransfersModel,
    layout: FilesLayout,
    snackbar: SnackbarHostState,
    newActions: NewActions,
    accountButton: @Composable () -> Unit,
    openSpaces: (() -> Unit)?,
) {
    val core = model.core
    var sharing by remember { mutableStateOf<FileEntry?>(null) }
    var showTransfers by remember { mutableStateOf(false) }
    var over by remember { mutableStateOf<Over?>(null) }

    LaunchedEffect(model) { model.messages.collect { snackbar.showSnackbar(it) } }

    sharing?.let { e ->
        val m = remember(e.path) { SharingModel(core, e) }
        SharingScreen(m, onClose = { sharing = null })
        return
    }
    if (showTransfers) {
        TransfersScreen(transfers, onClose = { showTransfers = false })
        return
    }
    FilesBody(model, transfers, layout, snackbar, newActions, accountButton, openSpaces,
        onSharing = { sharing = it }, onTransfers = { showTransfers = true }, over = over, setOver = { over = it })
}

/**
 * Hands files opened in [model] to Android (a viewer, the share sheet),
 * to [onWeb] for those Hearth's web screens open (office and Typst
 * documents), to [pdf] for PDFs (the PDF screen) and to [onBook] for
 * books (the native reader); SVG drawings open in the app's own picture
 * viewer (SvgViewer). Runs for the whole signed-in shell, so a file
 * opened from Home or a Copilot link opens too.
 */
@Composable
fun CollectOpenings(
    model: FilesModel,
    snackbar: SnackbarHostState,
    pdf: com.danvics.hearth.library.PdfOpening,
    onBook: (FileEntry) -> Unit,
    onWeb: suspend (next: String, title: String) -> Unit,
) {
    val context = LocalContext.current
    val noApp = stringResource(R.string.no_app)
    var svg by remember { mutableStateOf<Opening.Svg?>(null) }
    svg?.let { s ->
        SvgViewer(s, onShare = { model.sendFile(s.entry) }, onDownload = { model.download(s.entry) }, onClose = { svg = null })
    }
    var text by remember { mutableStateOf<Opening.Text?>(null) }
    text?.let { t ->
        TextViewer(
            t, onShare = { model.sendFile(t.entry) }, onDownload = { model.download(t.entry) },
            // A link in a Markdown file goes to the browser.
            onLink = { link ->
                if (link.startsWith("http://") || link.startsWith("https://")) {
                    runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(link))) }
                }
            },
            onSave = { words -> model.saveText(t.entry, words) },
            onClose = { text = null },
        )
    }
    LaunchedEffect(model) {
        model.openings.collect { o ->
            when (o) {
                is Opening.Svg -> {
                    Timings.end(Timings.OPEN_FILE)
                    svg = o
                }
                is Opening.Text -> {
                    Timings.end(Timings.OPEN_FILE)
                    text = o
                }
                is Opening.Web -> {
                    Timings.end(Timings.OPEN_FILE)
                    onWeb(o.next, o.title)
                }
                is Opening.Pdf -> {
                    Timings.end(Timings.OPEN_FILE)
                    pdf.open(o.entry.id, o.entry.path, o.entry.name)
                }
                is Opening.Book -> {
                    Timings.end(Timings.OPEN_FILE)
                    onBook(o.entry)
                }
                is Opening.View, is Opening.Send -> {
                    Timings.end(Timings.OPEN_FILE)
                    val e = if (o is Opening.View) o.entry else (o as Opening.Send).entry
                    val uri = DocumentsContract.buildDocumentUri(HearthDocumentsProvider.authority(context), e.path)
                    val mime = HearthDocumentsProvider.mimeOf(e)
                    val intent = if (o is Opening.View) {
                        Intent(Intent.ACTION_VIEW).setDataAndType(uri, mime)
                    } else {
                        Intent.createChooser(Intent(Intent.ACTION_SEND).setType(mime).putExtra(Intent.EXTRA_STREAM, uri), e.name)
                    }
                    try {
                        context.startActivity(intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION))
                    } catch (x: ActivityNotFoundException) {
                        snackbar.showSnackbar(noApp)
                    }
                }
            }
        }
    }
}

@Composable
private fun FilesBody(
    model: FilesModel,
    transfers: TransfersModel,
    layout: FilesLayout,
    snackbar: SnackbarHostState,
    newActions: NewActions,
    accountButton: @Composable () -> Unit,
    openSpaces: (() -> Unit)?,
    onSharing: (FileEntry) -> Unit,
    onTransfers: () -> Unit,
    over: Over?,
    setOver: (Over?) -> Unit,
) {
    val core = model.core
    val reading = com.danvics.hearth.library.LocalReading.current
    val act: (FileEntry, Action) -> Unit = { e, a ->
        when (a) {
            Action.Open -> {
                Timings.start(Timings.OPEN_FILE)
                model.openFile(e)
            }
            Action.Read -> reading?.read?.invoke(e)
            Action.Details -> model.details(e)
            Action.Send -> model.sendFile(e)
            Action.Sharing -> onSharing(e)
            Action.Favourite -> model.favourite(e, true)
            Action.Unfavourite -> model.favourite(e, false)
            Action.Keep -> model.keep(e, true)
            Action.Unkeep -> model.keep(e, false)
            Action.Download -> model.download(e)
            Action.Rename -> setOver(Over.Rename(e))
            Action.Move -> setOver(Over.MoveTo(e))
            Action.Copy -> setOver(Over.CopyTo(e))
            Action.Delete -> setOver(Over.Delete(e))
        }
    }

    // Below, "wide" is the details pane: whether a chosen file shows
    // beside the list (and stays chosen in it) or as a page over it.
    val wide = layout.detailsPane
    BackHandler(enabled = model.query != null || model.canGoBack(wide)) {
        if (model.query != null) model.search(null) else model.back(wide)
    }
    val selected = model.selected
    if (!wide && selected != null) {
        EntryPage(model, selected, act, onBack = { model.back(wide = false) })
    } else {
        Row(Modifier.fillMaxSize()) {
            if (layout.placesColumn) {
                PlacesColumn(model, openSpaces)
                VerticalDivider()
            }
            Box(Modifier.weight(1f)) {
                ListPane(model, transfers, layout, accountButton, snackbar, act, newActions, onTransfers, openSpaces)
            }
            if (wide) {
                VerticalDivider()
                Box(Modifier.weight(1f).fillMaxHeight().statusBarsPadding()) {
                    if (selected != null) EntryDetails(model, selected, act) else if (model.place == Place.MyFiles && model.query == null) FolderSummary(model.rows(model.current))
                }
            }
        }
    }

    when (val o = over) {
        is Over.Rename -> NameDialog(
            R.string.rename, R.string.rename, o.e.name, selectionEnd = EntryText.renameEnd(o.e.name, o.e.isDir),
            onDone = { model.rename(o.e, it); setOver(null) }, onDismiss = { setOver(null) },
        )
        is Over.MoveTo -> FolderPicker(core, R.string.move, R.string.move_here, o.e.path, onPick = { model.moveInto(o.e, it); setOver(null) }, onDismiss = { setOver(null) })
        // A copy may go beside its original (Hearth names it "<name> copy");
        // a folder is not copied into itself.
        is Over.CopyTo -> FolderPicker(
            core, R.string.copy, R.string.copy_here, o.e.path.takeIf { o.e.isDir },
            onPick = { model.copyInto(o.e, it); setOver(null) }, onDismiss = { setOver(null) },
            start = FilesModel.parentOf(o.e.path), itsOwnFolder = true,
        )
        is Over.Delete -> DeleteDialog(o.e, onDone = { model.delete(o.e); setOver(null) }, onDismiss = { setOver(null) })
        null -> Unit
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ListPane(
    model: FilesModel,
    transfers: TransfersModel,
    layout: FilesLayout,
    accountButton: @Composable () -> Unit,
    snackbar: SnackbarHostState,
    act: (FileEntry, Action) -> Unit,
    newActions: NewActions,
    onTransfers: () -> Unit,
    openSpaces: (() -> Unit)?,
) {
    // The details pane, as in FilesBody.
    val wide = layout.detailsPane
    val path = model.current
    val place = model.place
    val searching = model.query != null
    // Refresh on open: the cache is drawn already, Hearth's answer follows.
    LaunchedEffect(path, place) { model.refreshPlace() }
    // The folder on screen: Hearth's changes to it show by themselves.
    DisposableEffect(path, place) {
        model.watch(path.takeIf { place == Place.MyFiles })
        onDispose { model.watch(null) }
    }
    val atTop = place != Place.MyFiles || model.stack.size == 1
    Scaffold(
        topBar = {
            Column {
                if (searching) SearchBar(model) else TopAppBar(
                    colors = TopAppBarDefaults.topAppBarColors(containerColor = MaterialTheme.colorScheme.background, scrolledContainerColor = MaterialTheme.colorScheme.background),
                    title = { Text(title(model), maxLines = 1, overflow = TextOverflow.Ellipsis) },
                    navigationIcon = {
                        if (place == Place.MyFiles && model.stack.size > 1) {
                            IconButton(onClick = { model.back(wide) }) { Icon(painterResource(R.drawable.ic_arrow_back), stringResource(SharedR.string.back)) }
                        } else {
                            com.danvics.hearth.ui.LocalLeadButton.current?.invoke()
                        }
                    },
                    actions = {
                        if (model.offline) {
                            Icon(
                                painterResource(R.drawable.ic_offline), stringResource(R.string.offline),
                                Modifier.padding(horizontal = 12.dp).testTag("offline"), tint = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                        if (place == Place.Trash) TrashEmptyButton(model)
                        IconButton(onClick = { model.search("") }, modifier = Modifier.testTag("search")) { Icon(painterResource(R.drawable.ic_search), stringResource(R.string.search)) }
                        // Transfers once there are any: an arrows button on
                        // every bar with nothing behind it was noise.
                        if (transfers.transfers.isNotEmpty()) {
                            IconButton(onClick = onTransfers, modifier = Modifier.testTag("transfers-open")) {
                                BadgedBox(badge = { if (transfers.active > 0) Badge { Text(transfers.active.toString()) } }) {
                                    Icon(painterResource(R.drawable.ic_transfers), stringResource(R.string.transfers))
                                }
                            }
                        }
                        accountButton()
                    },
                )
                if (!searching && !layout.placesColumn && atTop) PlaceChips(model, openSpaces)
                if (!searching && place.shared) SharedTabs(model)
                if (!searching && place != Place.Trash) SortBar(model)
                if (model.fetching != null) LinearProgressIndicator(Modifier.fillMaxWidth().testTag("fetching"))
            }
        },
        // Phones: the shell's round New button; tablets: Files' own.
        floatingActionButton = { if (layout.ownNew && !searching && place == Place.MyFiles && canCreate(model)) NewButton(newActions) },
        snackbarHost = { SnackbarHost(snackbar) },
        containerColor = MaterialTheme.colorScheme.background,
    ) { padding ->
        val refreshing = when {
            searching -> false
            place == Place.MyFiles -> model.rows(path).refreshing
            place.list != null -> model.listRows(place.list).refreshing
            place == Place.Trash -> model.trashRefreshing
            else -> false
        }
        PullToRefreshBox(isRefreshing = refreshing, onRefresh = model::refreshPlace, modifier = Modifier.padding(padding).fillMaxSize()) {
            when {
                searching -> SearchContent(model, wide, act)
                place == Place.MyFiles -> {
                    val saved = rememberSaveableStateHolder()
                    saved.SaveableStateProvider(path) { FolderContent(model, model.rows(path), wide, act) }
                }
                place == Place.Offline -> EntryList(model, model.kept, wide, act, empty = R.drawable.ic_on_device)
                place == Place.Trash -> TrashContent(model)
                else -> ListContent(model, model.listRows(place.list!!), wide, act)
            }
        }
    }
    // The cold start's end (am start's "Fully drawn"): rows on screen, or a
    // folder known to be empty.
    ReportDrawnWhen { model.rows(model.current).let { it.count > 0 || it.listed } }
}

/** One may make things in the folder shown (Hearth's create right). */
internal fun canCreate(model: FilesModel): Boolean {
    if (model.stack.size == 1) return true
    val e = ended(null) { model.core.fileEntry(model.current) } ?: return true
    return e.perms and 4L != 0L
}

@Composable
private fun title(model: FilesModel): String = when {
    model.place == Place.MyFiles && model.current == FilesModel.ROOT -> stringResource(R.string.files)
    model.place == Place.MyFiles -> model.current.substringAfterLast('/')
    model.place.shared -> stringResource(R.string.shared)
    else -> stringResource(model.place.label)
}

/**
 * The sort head over a list, and its menu: Name, Date modified, Size, Kind (a second tap on the
 * one chosen turns its direction, as the web's column heads do), the
 * direction itself, and Folders first. The choice is the place's (Recent
 * keeps its own) and the core keeps it on the device.
 */
@Composable
private fun SortBar(model: FilesModel) {
    var open by remember { mutableStateOf(false) }
    val sort = model.sort
    // The list's head, as Drive's and the web's: the key and its arrow.
    Box(Modifier.fillMaxWidth().padding(start = 4.dp)) {
        TextButton(onClick = { open = true }, modifier = Modifier.testTag("sort")) {
            Icon(painterResource(R.drawable.ic_sort), null, Modifier.size(18.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
            Spacer(Modifier.width(6.dp))
            val key = SORT_KEYS.first { it.first == sort.key }.second
            Text(stringResource(key) + if (sort.descending) " ↓" else " ↑", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.labelLarge)
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }, modifier = Modifier.testTag("sort-menu")) {
            for ((key, label) in SORT_KEYS) {
                SortItem(label, sort.key == key, "sort:${key.name}") {
                    model.setSort(if (sort.key == key) sort.copy(descending = !sort.descending) else sort.copy(key = key))
                }
            }
            HorizontalDivider()
            SortItem(R.string.ascending, !sort.descending, "sort:asc") { model.setSort(sort.copy(descending = false)) }
            SortItem(R.string.descending, sort.descending, "sort:desc") { model.setSort(sort.copy(descending = true)) }
            HorizontalDivider()
            SortItem(R.string.folders_first, sort.foldersFirst, "sort:folders") { model.setSort(sort.copy(foldersFirst = !sort.foldersFirst)) }
        }
    }
}

/** The sort menu's keys and their labels, in the menu's order. */
private val SORT_KEYS = listOf(
    com.danvics.hearth.core.SortKey.NAME to R.string.sort_name,
    com.danvics.hearth.core.SortKey.MODIFIED to R.string.sort_modified,
    com.danvics.hearth.core.SortKey.SIZE to R.string.sort_size,
    com.danvics.hearth.core.SortKey.KIND to R.string.sort_kind,
)

/** One of the sort menu's rows: its label, a check when it is on. The
 *  menu stays open, so several choices are one visit. */
@Composable
private fun SortItem(label: Int, on: Boolean, tag: String, onClick: () -> Unit) {
    DropdownMenuItem(
        text = { Text(stringResource(label)) },
        trailingIcon = { if (on) Icon(painterResource(R.drawable.ic_check), null, tint = MaterialTheme.colorScheme.primary) },
        onClick = onClick,
        modifier = Modifier.testTag(tag).semantics { selected = on },
    )
}

/** Phones: the places as chips under the bar, in a row that scrolls
 *  sideways when they do not all fit (large text), the one shown kept in
 *  view. */
@Composable
private fun PlaceChips(model: FilesModel, openSpaces: (() -> Unit)?) {
    val scroll = rememberScrollState()
    Row(
        Modifier.fillMaxWidth().horizontalScroll(scroll).padding(start = 16.dp, end = 16.dp, top = 4.dp, bottom = 8.dp).testTag("places"),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        for (p in Place.top) {
            val on = model.place == p || (p == Place.SharedWithMe && model.place.shared)
            PlaceChip(stringResource(if (p == Place.SharedWithMe) R.string.shared else p.label), p.name, on) { model.show(p) }
            if (p == Place.SharedWithMe && openSpaces != null) {
                PlaceChip(stringResource(R.string.spaces), "Spaces", false, openSpaces)
            }
        }
    }
}

/** The current place stays selected while Spaces opens over Files. */
@Composable
private fun PlaceChip(label: String, name: String, on: Boolean, show: () -> Unit) {
    val bring = remember { androidx.compose.foundation.relocation.BringIntoViewRequester() }
    LaunchedEffect(on) { if (on) bring.bringIntoView() }
    FilterChip(
        selected = on, onClick = show,
        label = { Text(label, style = MaterialTheme.typography.bodyMedium) },
        shape = androidx.compose.foundation.shape.CircleShape,
        border = null,
        colors = FilterChipDefaults.filterChipColors(
            containerColor = com.danvics.hearth.ui.hearthColours.fill,
            labelColor = MaterialTheme.colorScheme.onSurface,
            selectedContainerColor = MaterialTheme.colorScheme.primaryContainer,
            selectedLabelColor = MaterialTheme.colorScheme.onPrimaryContainer,
        ),
        modifier = Modifier.height(36.dp).bringIntoViewRequester(bring).testTag("place:$name"),
    )
}

/** Tablets: the places in a column beside the list. */
@Composable
private fun PlacesColumn(model: FilesModel, openSpaces: (() -> Unit)?) {
    Column(Modifier.width(220.dp).fillMaxHeight().statusBarsPadding().verticalScroll(rememberScrollState()).padding(12.dp).testTag("places")) {
        for (p in Place.top) {
            val on = model.place == p || (p == Place.SharedWithMe && model.place.shared)
            NavigationDrawerItem(
                label = { Text(stringResource(if (p == Place.SharedWithMe) R.string.shared else p.label)) },
                icon = { Icon(painterResource(p.icon), null) },
                selected = on, onClick = { model.show(p) },
                modifier = Modifier.testTag("place:${p.name}"),
            )
            if (p == Place.SharedWithMe && openSpaces != null) {
                NavigationDrawerItem(
                    label = { Text(stringResource(R.string.spaces)) },
                    icon = { Icon(painterResource(R.drawable.ic_people), null) },
                    selected = false, onClick = openSpaces, modifier = Modifier.testTag("place:Spaces"),
                )
            }
        }
    }
}

@Composable
private fun SharedTabs(model: FilesModel) {
    val i = Place.sharedTabs.indexOf(model.place).coerceAtLeast(0)
    PrimaryTabRow(selectedTabIndex = i) {
        Place.sharedTabs.forEachIndexed { n, p ->
            Tab(selected = n == i, onClick = { model.show(p) }, text = { Text(stringResource(p.label)) }, modifier = Modifier.testTag("tab:${p.name}"))
        }
    }
}

/** The search field in place of the bar. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SearchBar(model: FilesModel) {
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    TopAppBar(
        title = {
            TextField(
                model.query.orEmpty(), { model.search(it) }, singleLine = true,
                placeholder = { Text(stringResource(R.string.search_files)) },
                colors = TextFieldDefaults.colors(focusedContainerColor = Color.Transparent, unfocusedContainerColor = Color.Transparent),
                modifier = Modifier.fillMaxWidth().focusRequester(focus).testTag("search-field"),
            )
        },
        navigationIcon = { IconButton(onClick = { model.search(null) }, modifier = Modifier.testTag("search-close")) { Icon(painterResource(R.drawable.ic_close), stringResource(R.string.close)) } },
    )
}

/** Tablets' New button and its menu: [actions] (New note and Quick
 *  capture, Office's documents, a Typst document, a folder, a photo,
 *  photos, files) into the folder shown, as the phones' New sheet. */
@Composable
private fun NewButton(actions: NewActions) {
    var open by remember { mutableStateOf(false) }
    Box {
        ExtendedFloatingActionButton(
            onClick = { open = true },
            icon = { Icon(painterResource(R.drawable.ic_add), null) },
            text = { Text(stringResource(R.string.new_)) },
            containerColor = MaterialTheme.colorScheme.primary,
            contentColor = MaterialTheme.colorScheme.onPrimary,
            shape = androidx.compose.foundation.shape.CircleShape,
            modifier = Modifier.testTag("new"),
        )
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            actions.note?.let { note -> NewItem(R.string.new_note, R.drawable.ic_app_notes, "new-note") { open = false; note() } }
            actions.capture?.let { capture -> NewItem(R.string.quick_capture, R.drawable.ic_note_quick, "new-capture") { open = false; capture() } }
            NewItem(R.string.new_text_file, R.drawable.ic_file_document, "new-text") { open = false; actions.text() }
            actions.office?.let { office ->
                for (c in OfficeChoice.ALL) NewItem(c.title, c.icon, c.tag) { open = false; office(c.kind) }
            }
            actions.typst?.let { typst -> NewItem(R.string.new_typst, R.drawable.ic_code, "new-typst") { open = false; typst() } }
            NewItem(R.string.new_folder, R.drawable.ic_folder_plus, "new-folder") { open = false; actions.folder() }
            NewItem(R.string.scan, R.drawable.ic_scan, "new-scan") { open = false; actions.scan() }
            NewItem(R.string.take_photo, R.drawable.ic_camera, "new-photo") { open = false; actions.photo() }
            NewItem(R.string.photos_videos, R.drawable.ic_image_add, "new-media") { open = false; actions.media() }
            NewItem(R.string.upload_files, R.drawable.ic_upload, "new-files") { open = false; actions.files() }
        }
    }
}

@Composable
private fun NewItem(label: Int, icon: Int, tag: String, onClick: () -> Unit) {
    DropdownMenuItem(text = { Text(stringResource(label)) }, leadingIcon = { Icon(painterResource(icon), null) }, onClick = onClick, modifier = Modifier.testTag(tag))
}

/** A row with its menu and its swipes (the same actions as the sheet's
 *  Make available offline and Add to favourites: [SwipeRow]). */
@Composable
private fun Item(model: FilesModel, e: FileEntry, selected: Boolean, act: (FileEntry, Action) -> Unit, sub: String? = null) {
    var menu by remember { mutableStateOf(false) }
    val open = { x: FileEntry ->
        if (!x.isDir) Timings.start(Timings.OPEN_FILE)
        model.open(x)
    }
    val fetch = model.fetchOf(e)
    val row = @Composable {
        EntryRow(model.core, e, selected, open, sub, fetch) {
            if (Action.of(e).isNotEmpty()) {
                Box {
                    MenuButton(e) { menu = true }
                    ItemMenu(model.core, e, menu, onDismiss = { menu = false }) { act(e, it) }
                }
            }
        }
    }
    // Not in one's files yet (a share to add first): nothing to swipe.
    if (e.path.isEmpty()) row() else SwipeRow(e, act, row)
}

/**
 * A row's swipes, as Outlook's and Files by Google's: towards the end,
 * Make available offline (or Remove download); towards the start, Add
 * to favourites (or Remove). Past the threshold the action runs and the
 * row springs back; the colour and icon behind say which it is.
 */
@Composable
private fun SwipeRow(e: FileEntry, act: (FileEntry, Action) -> Unit, content: @Composable () -> Unit) {
    val state = androidx.compose.material3.rememberSwipeToDismissBoxState()
    val kept = Action.Unkeep in Action.of(e)
    // The row as it is now (the lambda below outlives this composition).
    val now by androidx.compose.runtime.rememberUpdatedState(e)
    val run by androidx.compose.runtime.rememberUpdatedState(act)
    // Once per swipe that went past the threshold: the action, then the
    // row back in place with its new mark. (Not the box's onDismiss: that
    // is called again on every recomposition while the box is dismissed.)
    LaunchedEffect(state.settledValue) {
        val x = now
        val keptNow = Action.Unkeep in Action.of(x)
        when (state.settledValue) {
            androidx.compose.material3.SwipeToDismissBoxValue.StartToEnd -> run(x, if (keptNow) Action.Unkeep else Action.Keep)
            androidx.compose.material3.SwipeToDismissBoxValue.EndToStart -> run(x, if (x.favourite) Action.Unfavourite else Action.Favourite)
            androidx.compose.material3.SwipeToDismissBoxValue.Settled -> return@LaunchedEffect
        }
        state.snapTo(androidx.compose.material3.SwipeToDismissBoxValue.Settled)
    }
    androidx.compose.material3.SwipeToDismissBox(
        state = state,
        modifier = Modifier.testTag("swipe:${e.name}"),
        backgroundContent = {
            val toEnd = state.dismissDirection == androidx.compose.material3.SwipeToDismissBoxValue.StartToEnd
            val (fill, icon, label) = if (toEnd) {
                Triple(MaterialTheme.colorScheme.primary, if (kept) R.drawable.ic_remove_download else R.drawable.ic_make_offline, if (kept) R.string.remove_offline else R.string.keep_offline)
            } else {
                Triple(com.danvics.hearth.ui.favouriteColour(), if (e.favourite) R.drawable.ic_star_off else R.drawable.ic_star, if (e.favourite) R.string.remove_favourite else R.string.add_favourite)
            }
            Box(
                Modifier.fillMaxSize().background(fill).padding(horizontal = 24.dp),
                contentAlignment = if (toEnd) Alignment.CenterStart else Alignment.CenterEnd,
            ) {
                Icon(painterResource(icon), stringResource(label), tint = Color.White)
            }
        },
    ) {
        // The row's own ground while it moves, so the colour shows only
        // in the gap it leaves.
        Box(Modifier.fillMaxWidth().background(MaterialTheme.colorScheme.background)) { content() }
    }
}

@Composable
private fun FolderList(model: FilesModel, rows: FolderRows, wide: Boolean, act: (FileEntry, Action) -> Unit) {
    val state = rememberLazyListState()
    // Plain memory, not state: it is written while drawing.
    val drawn = remember(rows.path) { booleanArrayOf(false) }
    val selected = model.selected?.takeIf { wide }
    LazyColumn(
        state = state,
        contentPadding = UnderNewButton,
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
            if (e != null) Item(model, e, e.id == selected?.id, act)
        }
    }
}

/**
 * One folder's content. Only this changes when another folder opens (the
 * bar and the pull-to-refresh around it stay), and each folder keeps its
 * own scroll position while it is on the stack.
 */
@Composable
private fun FolderContent(model: FilesModel, rows: FolderRows, wide: Boolean, act: (FileEntry, Action) -> Unit) {
    when {
        rows.count > 0 -> FolderList(model, rows, wide, act)
        rows.listed -> Label(R.drawable.ic_folder, stringResource(R.string.empty_folder))
        model.offline -> Label(R.drawable.ic_offline, stringResource(R.string.offline))
    }
}

/** Room under the list for the New button (Files' own on a tablet, the
 *  shell's floating one over a phone's content), so the last row can be
 *  scrolled clear of it: its menu is never under the button. */
private val UnderNewButton = androidx.compose.foundation.layout.PaddingValues(bottom = 88.dp)

/** A list (favourites, recent, shared), its rows' second lines by kind. */
@Composable
private fun ListContent(model: FilesModel, rows: ListRows, wide: Boolean, act: (FileEntry, Action) -> Unit) {
    if (rows.count == 0) {
        if (rows.known) Label(model.place.icon, stringResource(R.string.nothing_here)) else if (model.offline) Label(R.drawable.ic_offline, stringResource(R.string.offline))
        return
    }
    val selected = model.selected?.takeIf { wide }
    LazyColumn(Modifier.fillMaxSize().testTag("list"), contentPadding = UnderNewButton) {
        items(count = rows.count) { i ->
            val r = rows.row(i) ?: return@items
            Item(model, r.entry, r.entry.id == selected?.id, act, subOf(model.place, r))
        }
    }
}

@Composable
private fun subOf(place: Place, r: ListEntry): String? = when (place) {
    Place.SharedWithMe -> stringResource(R.string.shared_by, r.owner) + " · " + stringResource(roleLabel(r.role))
    Place.SharedByMe -> r.owner + " · " + stringResource(roleLabel(r.role))
    Place.Links -> stringResource(roleLabel(r.role))
    else -> null
}

/** A short list read whole (Offline, a search on the device). */
@Composable
private fun EntryList(model: FilesModel, rows: List<FileEntry>, wide: Boolean, act: (FileEntry, Action) -> Unit, empty: Int) {
    if (rows.isEmpty()) {
        Label(empty, stringResource(R.string.nothing_here))
        return
    }
    val selected = model.selected?.takeIf { wide }
    LazyColumn(Modifier.fillMaxSize().testTag("list"), contentPadding = UnderNewButton) {
        items(rows.size) { i -> Item(model, rows[i], rows[i].path == selected?.path, act) }
    }
}

/** A search: what the device has at once, then what Hearth found. */
@Composable
private fun SearchContent(model: FilesModel, wide: Boolean, act: (FileEntry, Action) -> Unit) {
    val q = model.query.orEmpty()
    if (q.isBlank()) return
    val hearth = model.listRows(com.danvics.hearth.core.FileList.SEARCH)
    val here = model.foundHere
    val herePaths = here.map { it.path }.toSet()
    val selected = model.selected?.takeIf { wide }
    LazyColumn(Modifier.fillMaxSize().testTag("search-results")) {
        item { Heading(R.string.on_this_device) }
        if (here.isEmpty()) item { Quiet(R.string.nothing_found) }
        items(here.size) { i -> Item(model, here[i], here[i].path == selected?.path, act) }
        item { Heading(R.string.on_hearth) }
        if (hearth.refreshing) item { LinearProgressIndicator(Modifier.fillMaxWidth().padding(16.dp)) }
        val more = (0 until hearth.count).mapNotNull { hearth.row(it)?.entry }.filter { it.path !in herePaths }
        if (!hearth.refreshing && more.isEmpty()) item { Quiet(R.string.nothing_found) }
        items(more.size) { i -> Item(model, more[i], more[i].path == selected?.path, act) }
    }
}

@Composable
private fun Heading(label: Int) {
    Text(stringResource(label), style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(start = 16.dp, top = 12.dp, bottom = 4.dp))
}

@Composable
private fun Quiet(label: Int) {
    Text(stringResource(label), color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp))
}

/** A centred icon and label (and a second line): an empty or offline
 *  folder, a folder's summary. */
@Composable
private fun Label(icon: Int, text: String, second: String? = null) = com.danvics.hearth.ui.EmptyState(icon, text, second)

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
private fun EntryPage(model: FilesModel, e: FileEntry, act: (FileEntry, Action) -> Unit, onBack: () -> Unit) {
    Scaffold(
        topBar = {
            Column {
                TopAppBar(
                    title = { Text(e.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                    navigationIcon = { IconButton(onClick = onBack) { Icon(painterResource(R.drawable.ic_arrow_back), stringResource(SharedR.string.back)) } },
                )
                if (model.fetching != null) LinearProgressIndicator(Modifier.fillMaxWidth().testTag("fetching"))
            }
        },
    ) { padding -> Box(Modifier.padding(padding)) { EntryDetails(model, e, act) } }
}

/** A file's picture, name, facts, and what one can do with it. */
@Composable
fun EntryDetails(model: FilesModel, e: FileEntry, act: (FileEntry, Action) -> Unit) {
    // The row as the cache has it now (a favourite or a pin changed it).
    val live = (if (e.path.isEmpty()) null else ended(null) { model.core.fileEntry(e.path) }) ?: e
    LazyColumn(Modifier.fillMaxWidth().testTag("details")) {
        item {
            Row(Modifier.padding(16.dp), verticalAlignment = Alignment.CenterVertically) {
                Picture(model.core, live)
                Spacer(Modifier.width(16.dp))
                Text(live.name, style = MaterialTheme.typography.titleLarge)
            }
        }
        item {
            // The details' own buttons: everything but Details itself.
            val actions = Action.of(live) - Action.Details - Action.Read
            if (actions.isEmpty() && e.path.isEmpty()) {
                // Shared with one, not in one's files yet.
                val shareId = model.listRows(com.danvics.hearth.core.FileList.SHARED_WITH_ME).let { rows ->
                    (0 until rows.count).firstNotNullOfOrNull { i -> rows.row(i)?.takeIf { it.entry.id == e.id }?.shareId }
                }
                if (shareId != null) {
                    FilledTonalButton(onClick = { model.addToMyFiles(shareId) }, modifier = Modifier.padding(horizontal = 16.dp).testTag("add-to-my-files")) {
                        Text(stringResource(R.string.add_to_my_files))
                    }
                }
            }
            if (actions.isNotEmpty()) {
                androidx.compose.foundation.layout.FlowRow(Modifier.padding(horizontal = 12.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    for (a in actions) {
                        OutlinedButton(onClick = { act(live, a) }, modifier = Modifier.testTag("detail:${a.tag}")) {
                            ActionIcon(a)
                            Spacer(Modifier.width(6.dp))
                            Text(stringResource(a.label))
                        }
                    }
                }
            }
        }
        item {
            Fact(R.string.type, if (live.isDir) stringResource(R.string.folder) else live.mime)
            if (!live.isDir) Fact(R.string.size, EntryText.size(live.size))
            Fact(R.string.modified, EntryText.date(live.mtimeMs))
            when (live.shared) {
                "people" -> Fact(R.string.shared, stringResource(R.string.shared_people))
                "public" -> Fact(R.string.shared, stringResource(R.string.shared_public))
            }
            if (live.onDevice == OnDevice.KEPT) {
                val by = ended(null) { model.core.keptBy(live.path) }
                Fact(R.string.offline_files, if (by == null || by == live.path) stringResource(R.string.kept_offline) else stringResource(R.string.kept_by_folder, by.substringAfterLast('/')))
            }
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

