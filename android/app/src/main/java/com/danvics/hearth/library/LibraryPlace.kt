package com.danvics.hearth.library

import android.text.format.DateUtils
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.clearText
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.app.Timings
import com.danvics.hearth.core.LibraryBook
import com.danvics.hearth.ui.EmptyState
import com.danvics.hearth.ui.Gutter
import com.danvics.hearth.ui.hearthColours

/** A row's cover width, and Continue reading's cards'. */
private val ROW_COVER = 48.dp
private val CARD_COVER = 104.dp

/**
 * The Library (the web's /files/library), native: its title with Add, a
 * search, All / Books / PDFs, the shelves as chips, Continue reading's
 * covers, then every file as a row (its cover, title, author, the line
 * "Book · 40% · 2 days ago · 3 highlights", how far read, kept offline).
 * Drawn from the device in the first frame; Hearth's answer follows, and
 * pulling down asks again. A tap opens the file ([onOpen]); a row's menu
 * shelves it, keeps it offline, shows it in Files or takes it out of the
 * Library. Tablets get the rows in columns.
 *
 * [bottom] is the room the phones' bar takes; [account] the phones'
 * account button.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LibraryPlace(
    model: LibraryModel,
    wide: Boolean,
    bottom: Dp,
    account: (@Composable () -> Unit)?,
    onOpen: (LibraryBook) -> Unit,
    onShowInFiles: (LibraryBook) -> Unit,
    onProblem: (String) -> Unit,
) {
    var menu by remember { mutableStateOf<LibraryBook?>(null) }
    var shelving by remember { mutableStateOf<LibraryBook?>(null) }
    var managing by remember { mutableStateOf(false) }
    var adding by remember { mutableStateOf(false) }
    val needsHearth = stringResource(R.string.needs_hearth)
    LaunchedEffect(model) { model.problem.collect { onProblem(if (it == LibraryModel.OFFLINE) needsHearth else it) } }
    // Opened again (a book read in the reader meanwhile): the device's
    // shelf at once, Hearth's behind it.
    LaunchedEffect(model) { model.reload() }

    val shown = model.shown
    val words = rememberWords()
    val filtering = model.query.isNotBlank() || model.kind != KindFilter.All || model.shelf != null
    Column(Modifier.fillMaxSize().testTag("library")) {
        Head(account, onAdd = { adding = true })
        PullToRefreshBox(
            isRefreshing = model.refreshing,
            onRefresh = model::refresh,
            modifier = Modifier.fillMaxSize().testTag("library-refresh"),
        ) {
            LazyVerticalGrid(
                // One column on phones; on tablets as many as fit.
                columns = if (wide) GridCells.Adaptive(340.dp) else GridCells.Fixed(1),
                modifier = Modifier
                    .fillMaxSize()
                    .drawWithContent {
                        drawContent()
                        if (shown.isNotEmpty() || model.listed) Timings.end(LibraryModel.SHELF_SPAN)
                    }
                    .testTag("library-rows"),
                contentPadding = PaddingValues(bottom = bottom + 16.dp),
            ) {
                item(key = "search", span = { GridItemSpan(maxLineSpan) }, contentType = "search") {
                    SearchField(model, Modifier.padding(horizontal = Gutter, vertical = 6.dp))
                }
                item(key = "filters", span = { GridItemSpan(maxLineSpan) }, contentType = "filters") {
                    Filters(model, onManage = { managing = true })
                }
                if (!filtering && model.continuing.isNotEmpty()) {
                    item(key = "continue", span = { GridItemSpan(maxLineSpan) }, contentType = "continue") {
                        ContinueReading(model, onOpen)
                    }
                }
                if (shown.isEmpty()) {
                    item(key = "empty", span = { GridItemSpan(maxLineSpan) }, contentType = "empty") {
                        // Never read here and nothing kept: still loading.
                        if (!model.listed && model.items.isEmpty()) {
                            Box(Modifier.fillMaxWidth().height(240.dp))
                        } else {
                            EmptyState(
                                R.drawable.ic_app_library,
                                stringResource(if (filtering) R.string.nothing_found else R.string.nothing_read_yet),
                                modifier = Modifier.fillMaxWidth().heightIn(min = 280.dp).testTag("library-empty"),
                            )
                        }
                    }
                } else {
                    item(key = "all", span = { GridItemSpan(maxLineSpan) }, contentType = "head") {
                        if (!filtering && model.continuing.isNotEmpty()) Heading(stringResource(R.string.kind_all))
                    }
                    items(shown, key = { it.fileId }, contentType = { "row" }) { b ->
                        BookRow(model, b, words, model.fileKept(b), onOpen = { onOpen(b) }, onMenu = { menu = b })
                    }
                }
            }
        }
    }

    menu?.let { b ->
        BookMenu(
            model.core, b, model.fileKept(b),
            onDismiss = { menu = null },
            onShelves = { shelving = b },
            onKeep = { model.keepOffline(b, !model.fileKept(b)) },
            onShowInFiles = { onShowInFiles(b) },
            onForget = { model.forget(b) },
        )
    }
    shelving?.let { b ->
        // The row as the model has it now (its shelves change as ticked).
        val now = model.items.firstOrNull { it.fileId == b.fileId } ?: b
        ShelvesForBook(model, now, onDismiss = { shelving = null })
    }
    if (managing) ManageShelves(model, onDismiss = { managing = false })
    if (adding) {
        BookPicker(model.core, onPick = { e -> adding = false; onOpen(bookOf(e)) }, onDismiss = { adding = false })
    }
}

/** Whether [b] is kept offline (the model's set, read with the shelf). */
fun LibraryModel.fileKept(b: LibraryBook) = b.fileId in kept

/** The title row: the shell's lead button (the Copilot's) when there is
 *  one, the place's name large, Add, the account (phones). */
@Composable
private fun Head(account: (@Composable () -> Unit)?, onAdd: () -> Unit) {
    val lead = com.danvics.hearth.ui.LocalLeadButton.current
    Row(
        Modifier.fillMaxWidth().statusBarsPadding().padding(start = if (lead != null) 4.dp else Gutter, end = 4.dp, top = 8.dp).heightIn(min = 56.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        lead?.invoke()
        Text(
            stringResource(R.string.library), style = MaterialTheme.typography.displaySmall,
            maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f).testTag("library-title"),
        )
        IconButton(onClick = onAdd, modifier = Modifier.testTag("library-add")) {
            Icon(painterResource(R.drawable.ic_book_add), stringResource(R.string.add_to_library))
        }
        account?.invoke()
    }
}

/** The search: a soft pill (as Notes' and Files'); each keystroke filters. */
@Composable
private fun SearchField(model: LibraryModel, modifier: Modifier) {
    val state = rememberTextFieldState(model.query)
    LaunchedEffect(state) { snapshotFlow { state.text.toString() }.collect(model::search) }
    if (model.query.isNotEmpty()) androidx.activity.compose.BackHandler { state.clearText() }
    Row(
        modifier.fillMaxWidth().heightIn(min = 44.dp).background(hearthColours.fill, CircleShape).padding(horizontal = 14.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(painterResource(R.drawable.ic_search), null, Modifier.size(20.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.width(8.dp))
        Box(Modifier.weight(1f)) {
            if (state.text.isEmpty()) Text(stringResource(R.string.search), style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
            BasicTextField(
                state = state,
                modifier = Modifier.fillMaxWidth().testTag("library-search"),
                textStyle = MaterialTheme.typography.bodyLarge.copy(color = MaterialTheme.colorScheme.onSurface),
                lineLimits = TextFieldLineLimits.SingleLine,
                cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
            )
        }
    }
}

/** All / Books / PDFs, then the shelves as chips (when there are any)
 *  and the way to manage them. */
@Composable
private fun Filters(model: LibraryModel, onManage: () -> Unit) {
    Column(Modifier.fillMaxWidth().padding(vertical = 4.dp)) {
        val kinds = listOf(KindFilter.All to R.string.kind_all, KindFilter.Books to R.string.kind_books, KindFilter.Pdfs to R.string.kind_pdfs)
        SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth().padding(horizontal = Gutter)) {
            kinds.forEachIndexed { i, (k, label) ->
                SegmentedButton(
                    selected = model.kind == k,
                    onClick = { model.show(k) },
                    shape = SegmentedButtonDefaults.itemShape(i, kinds.size),
                    modifier = Modifier.testTag("kind:${k.name.lowercase()}"),
                    icon = {},
                ) { Text(stringResource(label), maxLines = 1) }
            }
        }
        Row(
            Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = Gutter),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            for (s in model.shelves) {
                ShelfChip(
                    text = s.name,
                    selected = model.shelf == s.id,
                    onClick = { model.pickShelf(s.id) },
                    modifier = Modifier.testTag("shelf:${s.name}"),
                )
            }
            ShelfChip(
                text = stringResource(R.string.shelves),
                selected = false,
                onClick = onManage,
                icon = R.drawable.ic_shelf,
                modifier = Modifier.testTag("shelves-manage"),
            )
        }
    }
}

/**
 * A filter chip that grows with the text size: Material's own keeps its
 * 32 dp height and clips large text, so this one has 32 dp as its least.
 */
@Composable
private fun ShelfChip(text: String, selected: Boolean, onClick: () -> Unit, modifier: Modifier = Modifier, icon: Int? = null) {
    val colours = MaterialTheme.colorScheme
    Surface(
        selected = selected,
        onClick = onClick,
        shape = RoundedCornerShape(8.dp),
        color = if (selected) colours.secondaryContainer else Color.Transparent,
        contentColor = if (selected) colours.onSecondaryContainer else colours.onSurfaceVariant,
        border = if (selected) null else BorderStroke(1.dp, colours.outlineVariant),
        modifier = modifier.semantics { role = Role.Checkbox },
    ) {
        Row(
            Modifier.defaultMinSize(minHeight = 32.dp).padding(start = if (icon != null) 8.dp else 16.dp, end = 16.dp, top = 4.dp, bottom = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (icon != null) {
                Icon(painterResource(icon), null, Modifier.padding(end = 8.dp).size(18.dp), tint = colours.primary)
            }
            Text(text, style = MaterialTheme.typography.labelLarge, maxLines = 1)
        }
    }
}

@Composable
private fun Heading(text: String) {
    Text(text, style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(start = Gutter, top = 16.dp, bottom = 4.dp))
}

/** Continue reading: the covers of what is being read, a line of cards
 *  to scroll sideways, each with its title and how far read. */
@Composable
private fun ContinueReading(model: LibraryModel, onOpen: (LibraryBook) -> Unit) {
    Column(Modifier.fillMaxWidth().testTag("library-continue")) {
        Heading(stringResource(R.string.continue_reading))
        LazyRow(
            contentPadding = PaddingValues(horizontal = Gutter),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            items(model.continuing, key = { it.fileId }) { b ->
                Column(
                    Modifier.width(CARD_COVER).clickable { onOpen(b) }.testTag("continue:${b.title}"),
                ) {
                    Cover(model.core, b, CARD_COVER)
                    Spacer(Modifier.height(6.dp))
                    Progress(b, Modifier.width(CARD_COVER))
                    Text(b.title, style = MaterialTheme.typography.labelLarge, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 6.dp))
                }
            }
        }
    }
}

/** How far read, as a thin bar. */
@Composable
private fun Progress(b: LibraryBook, modifier: Modifier) {
    val p = LibraryText.percentOf(b)
    LinearProgressIndicator(
        progress = { p / 100f },
        modifier = modifier.height(3.dp).semantics { contentDescription = "$p%" },
        trackColor = MaterialTheme.colorScheme.surfaceVariant,
        drawStopIndicator = {},
        gapSize = 0.dp,
    )
}

/** A file of the shelf. */
@Composable
private fun BookRow(model: LibraryModel, b: LibraryBook, words: LibraryText.Words, kept: Boolean, onOpen: () -> Unit, onMenu: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable(onClick = onOpen).padding(start = Gutter, top = 10.dp, bottom = 10.dp).testTag("book:${b.title}"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Cover(model.core, b, ROW_COVER)
        Spacer(Modifier.width(16.dp))
        Column(Modifier.weight(1f)) {
            Text(b.title, style = MaterialTheme.typography.bodyLarge, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (b.author.isNotEmpty()) {
                Text(b.author, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (kept) {
                    Icon(
                        painterResource(R.drawable.ic_on_device), stringResource(R.string.kept_offline),
                        Modifier.size(14.dp).testTag("kept:${b.title}"), tint = MaterialTheme.colorScheme.primary,
                    )
                    Spacer(Modifier.width(4.dp))
                }
                Text(
                    LibraryText.line(b, words), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.testTag("line:${b.title}"),
                )
            }
            if (LibraryText.percentOf(b) > 0) Progress(b, Modifier.padding(top = 6.dp).fillMaxWidth(0.6f))
        }
        IconButton(onClick = onMenu, modifier = Modifier.testTag("book-menu:${b.title}")) {
            Icon(painterResource(R.drawable.ic_more), stringResource(R.string.more), tint = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

/** The line's words from the app's resources. */
@Composable
private fun rememberWords(): LibraryText.Words {
    // The resources of the configuration shown (a language changed while
    // the app runs redraws the line in the new one).
    val res = androidx.compose.ui.platform.LocalResources.current
    val book = stringResource(R.string.kind_book)
    val pdf = stringResource(R.string.kind_pdf)
    return remember(res, book, pdf) {
        object : LibraryText.Words {
            override fun book() = book
            override fun pdf() = pdf
            override fun percent(p: Int) = res.getString(R.string.percent_read, p)
            override fun highlights(n: Int) = res.getQuantityString(R.plurals.highlights_n, n, n)
            override fun ago(ms: Long) = DateUtils.getRelativeTimeSpanString(ms, System.currentTimeMillis(), DateUtils.MINUTE_IN_MILLIS).toString()
        }
    }
}

/** A file picked to add, as a shelf row (what [LibraryPlace]'s onOpen takes). */
internal fun bookOf(e: com.danvics.hearth.core.FileEntry) = LibraryBook(
    fileId = e.id, path = e.path, name = e.name,
    kind = if (com.danvics.hearth.files.WebKind.of(e) == com.danvics.hearth.files.WebKind.Pdf) com.danvics.hearth.core.BookKind.PDF else com.danvics.hearth.core.BookKind.EPUB,
    title = e.name.substringBeforeLast('.'), author = "", percent = 0.0, readAtMs = 0, openedAtMs = 0, marks = 0, shelves = emptyList(),
)
