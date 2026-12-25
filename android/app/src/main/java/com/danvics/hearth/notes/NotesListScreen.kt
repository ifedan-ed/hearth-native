package com.danvics.hearth.notes

import com.danvics.hearth.shared.R as SharedR
import android.text.format.DateFormat
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.input.clearText
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SwipeToDismissBox
import androidx.compose.material3.SwipeToDismissBoxValue
import androidx.compose.material3.Text
import androidx.compose.material3.rememberSwipeToDismissBoxState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.app.Timings
import com.danvics.hearth.core.NoteFolderKind
import com.danvics.hearth.core.NoteGroup
import com.danvics.hearth.core.NoteRow
import com.danvics.hearth.core.NoteScopeArg
import com.danvics.hearth.ui.EmptyState
import com.danvics.hearth.ui.Gutter
import com.danvics.hearth.ui.hearthColours
import kotlinx.coroutines.flow.first

/** Runs of white space (a snippet's line breaks among them). */
private val SPACES = Regex("\\s+")

/** A card's corners (Apple Notes' rounded groups, Hearth's 20 dp cards). */
internal val CARD = 20.dp

/**
 * A folder's notes, as Apple Notes lists them: its name large with how
 * many notes it holds, then the notes grouped (Pinned, Today, Previous 7
 * Days, ...) each group a rounded card of three-line rows (the title in
 * bold; the time and the first words; the folder). A tap opens a note, a
 * long press its sheet; a swipe to the end pins it, to the start deletes
 * it. Drawn from the device in the first frame; Hearth's answer follows.
 *
 * [onFolders] is the way back to the folders (null when they are shown
 * beside); a search field heads the list (Google Keep's). [bottom] is
 * the room the phones' bar takes. [leadBeside]: the Copilot's button
 * follows the way back (a tablet's two panes, where the list heads
 * Notes; a phone's folders hold it instead).
 */
@Composable
fun NotesList(
    model: NotesModel,
    selected: String?,
    onFolders: (() -> Unit)?,
    bottom: androidx.compose.ui.unit.Dp,
    account: (@Composable () -> Unit)?,
    onNew: (() -> Unit)? = null,
    onCapture: (() -> Unit)? = null,
    leadBeside: Boolean = false,
) {
    val context = LocalContext.current
    var sheet by remember { mutableStateOf<NoteRow?>(null) }
    var moving by remember { mutableStateOf<NoteRow?>(null) }
    val list = rememberLazyListState()
    val searching = model.query != null
    val showsDiary = model.showsDiary && !searching
    // More rows as the list nears its end.
    LaunchedEffect(list, model.rows, showsDiary) {
        snapshotFlow { list.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: 0 }.collect { last ->
            if (!searching && !showsDiary && last >= list.layoutInfo.totalItemsCount - 20) model.more()
        }
    }
    val rows = if (searching) model.found else model.rows
    val groups by remember(rows) { derivedStateOf { NoteText.groups(rows) } }
    // A new note can move while the previous editor finishes saving.
    // Recheck the new row when Hearth replaces the device id. Once the
    // person drags the list, leave their place alone.
    var revealed by remember(model.opened) { mutableStateOf<String?>(null) }
    var moved by remember(model.opened) { mutableStateOf(false) }
    if (!moved && !searching && !showsDiary && selected != null && selected == model.fresh) {
        LaunchedEffect(list, model.opened) {
            list.interactionSource.interactions.first { it is DragInteraction.Start }
            moved = true
        }
        if (revealed != selected) {
            val index = NoteText.revealIndex(groups, selected)
            if (index != null) LaunchedEffect(list, selected, index) {
                val view = list.layoutInfo
                val visible = view.visibleItemsInfo.any {
                    it.key == "row:$selected" && it.offset >= view.viewportStartOffset && it.offset + it.size <= view.viewportEndOffset
                }
                if (!moved && (revealed == null || !visible)) list.scrollToItem(index)
                revealed = selected
            }
        }
    }
    val h24 = DateFormat.is24HourFormat(context)
    val fixed = groupNames()

    Column(Modifier.fillMaxSize().testTag("notes-list")) {
        Head(model, onFolders, account, onNew, onCapture, leadBeside)
        SearchField(model, Modifier.padding(horizontal = Gutter, vertical = 6.dp))
        if (searching) androidx.activity.compose.BackHandler { model.search(null) }
        if (showsDiary) LaunchedEffect(model.diary.today) { model.nextDay() }
        if (rows.isEmpty() && !showsDiary) {
            // A tag's pages, still on their way.
            if (!searching && model.loadingTag != null) return@Column
            EmptyState(R.drawable.ic_app_notes, stringResource(if (searching) R.string.nothing_found else R.string.no_notes))
            return@Column
        }
        LazyColumn(
            state = list,
            modifier = Modifier
                .fillMaxSize()
                .drawWithContent {
                    drawContent()
                    Timings.end(NotesModel.LIST_SPAN)
                }
                .testTag("notes-rows"),
            contentPadding = PaddingValues(start = Gutter, end = Gutter, bottom = bottom + 16.dp),
        ) {
            val card: LazyListScope.(List<NoteRow>) -> Unit = { members ->
                rowsCard(members, h24, selected, model, placed = !showsDiary, onOpen = { Timings.start(NotesModel.OPEN_SPAN); model.openNote(it.id) }, onSheet = { sheet = it }, onFile = { moving = it })
            }
            if (showsDiary) {
                diary(model, selected, card)
                return@LazyColumn
            }
            for ((group, members) in groups) {
                groupHead(NoteText.heading(group, fixed))
                card(members)
            }
        }
    }

    sheet?.let { row ->
        NoteSheet(
            row,
            onDismiss = { sheet = null },
            onPin = { model.pin(row, !row.pinned) },
            onMove = { moving = row },
            onShare = { shareNote(context, model.core, row) },
            onDelete = { model.delete(row) },
        )
    }
    moving?.let { row -> MoveSheet(model.books, row.sectionId, onDismiss = { moving = null }) { model.move(row, it) } }
}

/** The fixed groups' names in the app's language. */
@Composable
private fun groupNames(): (NoteGroup) -> String {
    val pinned = stringResource(R.string.pinned)
    val today = stringResource(R.string.today)
    val week = stringResource(R.string.previous_7_days)
    val month = stringResource(R.string.previous_30_days)
    return { g ->
        when (g) {
            NoteGroup.Pinned -> pinned
            NoteGroup.Today -> today
            NoteGroup.Previous7 -> week
            else -> month
        }
    }
}

/** A group's heading. */
private fun LazyListScope.groupHead(name: String) {
    item(key = "group:$name", contentType = "head") {
        Text(
            name,
            style = MaterialTheme.typography.headlineSmall,
            modifier = Modifier.padding(start = 4.dp, top = 20.dp, bottom = 8.dp).testTag("group:$name"),
        )
    }
}

/** A group's rows as one rounded card, each with its folder when
 *  [placed]. */
private fun LazyListScope.rowsCard(
    rows: List<NoteRow>,
    h24: Boolean,
    selected: String?,
    model: NotesModel,
    placed: Boolean,
    onOpen: (NoteRow) -> Unit,
    onSheet: (NoteRow) -> Unit,
    onFile: (NoteRow) -> Unit,
) {
    for ((i, row) in rows.withIndex()) {
        val shape = RoundedCornerShape(
            topStart = if (i == 0) CARD else 0.dp, topEnd = if (i == 0) CARD else 0.dp,
            bottomStart = if (i == rows.lastIndex) CARD else 0.dp, bottomEnd = if (i == rows.lastIndex) CARD else 0.dp,
        )
        item(key = "row:${row.id}", contentType = "row") {
            SwipeRow(row, shape, model, onFile) {
                NoteRowView(row, if (placed) Folders.placeOf(model.books, row) else null, h24, i < rows.lastIndex, row.id == selected, { onOpen(row) }, { onSheet(row) })
            }
        }
    }
}

/**
 * A row's swipes: towards the end it is pinned or unpinned (the accent
 * behind, the pin), or, in the inbox, filed into a notebook ([onFile]:
 * the folder colour, the move icon, the sections to pick from); towards
 * the start it is deleted (the danger colour, the bin). The row springs
 * back after a pin or a filing; a deleted one leaves.
 */
@Composable
private fun SwipeRow(row: NoteRow, shape: Shape, model: NotesModel, onFile: (NoteRow) -> Unit, content: @Composable () -> Unit) {
    val state = rememberSwipeToDismissBoxState()
    val inbox = model.inInbox(row)
    LaunchedEffect(state.currentValue) {
        when (state.currentValue) {
            SwipeToDismissBoxValue.StartToEnd -> {
                if (inbox) onFile(row) else model.pin(row, !row.pinned)
                state.snapTo(SwipeToDismissBoxValue.Settled)
            }
            SwipeToDismissBoxValue.EndToStart -> model.delete(row)
            SwipeToDismissBoxValue.Settled -> Unit
        }
    }
    SwipeToDismissBox(
        state = state,
        modifier = Modifier.clip(shape).testTag("swipe:${row.title}"),
        backgroundContent = {
            val toEnd = state.dismissDirection == SwipeToDismissBoxValue.StartToEnd
            val colour = if (!toEnd) MaterialTheme.colorScheme.error else if (inbox) hearthColours.folder else MaterialTheme.colorScheme.primary
            Box(
                Modifier.fillMaxSize().background(if (state.dismissDirection == SwipeToDismissBoxValue.Settled) Color.Transparent else colour).padding(horizontal = 24.dp),
                contentAlignment = if (toEnd) Alignment.CenterStart else Alignment.CenterEnd,
            ) {
                if (state.dismissDirection != SwipeToDismissBoxValue.Settled) {
                    Icon(
                        painterResource(
                            when {
                                !toEnd -> R.drawable.ic_delete
                                inbox -> R.drawable.ic_note_move
                                row.pinned -> R.drawable.ic_pin_off
                                else -> R.drawable.ic_pin
                            },
                        ),
                        null, tint = if (toEnd) Color.White.takeIf { inbox } ?: MaterialTheme.colorScheme.onPrimary else MaterialTheme.colorScheme.onError,
                    )
                }
            }
        },
    ) {
        Box(Modifier.background(hearthColours.fill, shape)) { content() }
    }
}

/** The most lines a day's written date takes (the largest text, in a
 *  tablet's narrow list). */
private const val DAY_LINES = 3

/** A note's three lines: its title in bold; the time and its first words
 *  (or "No additional text"); its folder ([place]; null in a diary's own
 *  list, whose pages are all in it). A diary's day is never cut short: its
 *  number is in the middle of the date. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun NoteRowView(row: NoteRow, place: String?, h24: Boolean, divider: Boolean, selected: Boolean, onOpen: () -> Unit, onSheet: () -> Unit) {
    val muted = MaterialTheme.colorScheme.onSurfaceVariant
    val stamp = remember(row.updatedMs, row.stamp, h24) {
        NoteText.stamp(row, java.util.TimeZone.getDefault().getOffset(row.updatedMs) / 60_000, h24)
    }
    Column(
        Modifier
            .fillMaxWidth()
            .background(if (selected) MaterialTheme.colorScheme.primaryContainer else hearthColours.fill)
            .combinedClickable(onClick = onOpen, onLongClick = onSheet)
            .testTag("note:${row.title}"),
    ) {
        Column(Modifier.padding(start = 20.dp, end = 16.dp, top = 12.dp, bottom = 12.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    remember(row.title, row.day) { DiaryDays.title(row) }.ifBlank { stringResource(R.string.new_note) },
                    style = MaterialTheme.typography.titleMedium.copy(fontSize = MaterialTheme.typography.bodyLarge.fontSize * 1.06f),
                    maxLines = if (row.day == null) 1 else DAY_LINES, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false),
                )
                if (row.pinned) {
                    Spacer(Modifier.width(6.dp))
                    Icon(painterResource(R.drawable.ic_pin_on), stringResource(R.string.pinned), Modifier.size(14.dp), tint = muted)
                }
            }
            Spacer(Modifier.height(2.dp))
            Row {
                Text(stamp, style = MaterialTheme.typography.bodyMedium, color = muted, maxLines = 1)
                Spacer(Modifier.width(8.dp))
                // The page's words on one line (a checklist's items one after
                // another), as many as fit.
                Text(
                    remember(row.snippet) { row.snippet.replace(SPACES, " ").trim() }.ifBlank { stringResource(R.string.no_text) },
                    style = MaterialTheme.typography.bodyMedium, color = muted, maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
            }
            if (place != null) {
                Spacer(Modifier.height(2.dp))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Icon(painterResource(R.drawable.ic_folder_line), null, Modifier.size(15.dp), tint = muted)
                    Spacer(Modifier.width(4.dp))
                    Text(place, style = MaterialTheme.typography.bodyMedium, color = muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
        }
        if (divider) HorizontalDivider(Modifier.padding(start = 20.dp), color = MaterialTheme.colorScheme.outlineVariant)
    }
}

/** The list's head: the way back to the folders, the Copilot (unless a
 *  phone's folders hold it), Quick capture, the account, New note
 *  (tablets: phones have the shell's round New button); the folder's name
 *  large and how many notes it holds. */
@Composable
private fun Head(
    model: NotesModel,
    onFolders: (() -> Unit)?,
    account: (@Composable () -> Unit)?,
    onNew: (() -> Unit)?,
    onCapture: (() -> Unit)?,
    leadBeside: Boolean,
) {
    Column(Modifier.fillMaxWidth().statusBarsPadding().padding(horizontal = Gutter)) {
        val lead = com.danvics.hearth.ui.LocalLeadButton.current
        if (onFolders != null || account != null || onNew != null || onCapture != null || lead != null) {
            Row(Modifier.fillMaxWidth().height(52.dp), verticalAlignment = Alignment.CenterVertically) {
                if (onFolders != null) {
                    // Back to the folders. On phones the Copilot stays on
                    // the folders' bar (their first screen of Notes); on a
                    // tablet's two panes this bar heads Notes, so it
                    // follows the arrow.
                    BarIcon(R.drawable.ic_arrow_back, stringResource(R.string.folders), "notes-folders", onClick = onFolders)
                    if (leadBeside) lead?.invoke()
                } else {
                    lead?.invoke()
                }
                Spacer(Modifier.weight(1f))
                if (onCapture != null) BarIcon(R.drawable.ic_note_quick, stringResource(R.string.quick_capture), "notes-capture", onClick = onCapture)
                account?.invoke()
                if (onNew != null) BarIcon(R.drawable.ic_compose, stringResource(R.string.new_note), "notes-new", onClick = onNew)
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                model.scopeName ?: stringResource(R.string.notes),
                style = MaterialTheme.typography.displaySmall,
                maxLines = 1, overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f).padding(top = 4.dp).testTag("notes-title"),
            )
            if (model.showsDiary && model.diary.canEdit) {
                Button(onClick = model::openToday, enabled = !model.openingDay, modifier = Modifier.padding(start = 12.dp).testTag("diary-today")) {
                    Text(stringResource(R.string.today), maxLines = 1)
                }
            }
        }
        Text(
            pluralStringResource(R.plurals.notes_n, model.count, model.count),
            style = MaterialTheme.typography.bodyLarge,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.testTag("notes-count"),
        )
    }
}

/** The search field: a soft pill; each keystroke searches. */
@Composable
private fun SearchField(model: NotesModel, modifier: Modifier) {
    val state = rememberTextFieldState(model.query.orEmpty())
    LaunchedEffect(state) {
        // An empty field ends the search.
        snapshotFlow { state.text.toString() }.collect { q -> model.search(q.ifEmpty { null }) }
    }
    // Back while searching: the field is emptied with the search.
    LaunchedEffect(model.query) { if (model.query == null && state.text.isNotEmpty()) state.clearText() }
    Row(
        modifier.heightIn(min = 44.dp).background(hearthColours.fill, CircleShape).padding(horizontal = 14.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(painterResource(R.drawable.ic_search), null, Modifier.size(20.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.width(8.dp))
        Box(Modifier.weight(1f)) {
            if (state.text.isEmpty()) Text(stringResource(R.string.search), style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
            BasicTextField(
                state = state,
                modifier = Modifier.fillMaxWidth().testTag("notes-search"),
                textStyle = MaterialTheme.typography.bodyLarge.copy(color = MaterialTheme.colorScheme.onSurface),
                lineLimits = androidx.compose.foundation.text.input.TextFieldLineLimits.SingleLine,
                cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
            )
        }
    }
}

/**
 * The folders (Apple Notes' Folders screen): every note, the tags
 * ([TagsList] in the same place), then each notebook with its sections in a rounded card, each with how many notes
 * it holds; New note and Quick Note to pin to the home screen. New
 * notebook in the bar; a long press on a notebook or section opens its
 * actions (NotesFolders.kt). [onBack]: phones' way back to the list (null
 * in a pane).
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun FoldersList(
    model: NotesModel,
    onPick: (NoteScopeArg) -> Unit,
    onBack: (() -> Unit)?,
    account: (@Composable () -> Unit)?,
    root: Boolean = false,
    onNew: (() -> Unit)? = null,
    onCapture: (() -> Unit)? = null,
) {
    // The open folder is marked where the list is beside (tablets); the
    // phones' first screen marks none, as Apple Notes' folders.
    val scope = if (root) null else model.scope
    val context = LocalContext.current
    if (model.atTags) {
        androidx.activity.compose.BackHandler { model.atTags = false }
        TagsList(model, scope, onPick, onBack = { model.atTags = false })
        FolderDialogs(model)
        return
    }
    Column(Modifier.fillMaxSize().testTag("notes-folders-list")) {
        Column(Modifier.fillMaxWidth().statusBarsPadding().padding(horizontal = Gutter)) {
            Row(Modifier.fillMaxWidth().height(52.dp), verticalAlignment = Alignment.CenterVertically) {
                if (onBack != null) BarIcon(R.drawable.ic_arrow_back, stringResource(SharedR.string.back), "folders-back", onClick = onBack)
                // The phones' first screen of Notes: the Copilot at its start.
                if (root) com.danvics.hearth.ui.LocalLeadButton.current?.invoke()
                Spacer(Modifier.weight(1f))
                BarIcon(R.drawable.ic_folder_plus, stringResource(R.string.new_notebook), "folders-new") { model.editing = FolderEdit.NewNotebook }
                if (onCapture != null) BarIcon(R.drawable.ic_note_quick, stringResource(R.string.quick_capture), "notes-capture", onClick = onCapture)
                account?.invoke()
                if (onNew != null) BarIcon(R.drawable.ic_compose, stringResource(R.string.new_note), "notes-new", onClick = onNew)
            }
            Text(stringResource(R.string.folders), style = MaterialTheme.typography.displaySmall, modifier = Modifier.padding(top = 4.dp, bottom = 8.dp))
        }
        LazyColumn(Modifier.fillMaxSize().testTag("folders-rows"), contentPadding = PaddingValues(start = Gutter, end = Gutter, bottom = 24.dp)) {
            item(key = "all") {
                Column(Modifier.clip(RoundedCornerShape(CARD)).background(hearthColours.fill)) {
                    FolderRow(R.drawable.ic_app_notes, MaterialTheme.colorScheme.primary, stringResource(R.string.all_notes), model.allCount, scope == NoteScopeArg.All, "folder:all") {
                        onPick(NoteScopeArg.All)
                    }
                    HorizontalDivider(Modifier.padding(start = 56.dp), color = MaterialTheme.colorScheme.outlineVariant)
                    FolderRow(R.drawable.ic_task_label, MaterialTheme.colorScheme.primary, stringResource(R.string.tags), model.tags.size, scope is NoteScopeArg.Tag, "folder:tags") {
                        model.atTags = true
                    }
                }
            }
            for (b in Folders.ordered(model.books)) {
                val days = b.sections.singleOrNull()?.takeIf { b.diary }
                if (days != null) {
                    // A diary is one row: its one section is all of it.
                    item(key = "diary:${b.id}") {
                        Column(Modifier.padding(top = 20.dp).clip(RoundedCornerShape(CARD)).background(hearthColours.fill)) {
                            val on = (scope as? NoteScopeArg.Section)?.id == days.id
                            val book = NoteFolder(NoteFolderKind.NOTEBOOK, b.id, b.name)
                            FolderRow(R.drawable.ic_app_calendar, MaterialTheme.colorScheme.primary, b.name, model.sectionCounts[days.id] ?: 0, on, "diary:${b.name}", actionsOf(model, book)) {
                                onPick(NoteScopeArg.Section(days.id))
                            }
                        }
                    }
                    continue
                }
                val book = NoteFolder(NoteFolderKind.NOTEBOOK, b.id, b.name)
                item(key = "book:${b.id}") {
                    Text(
                        b.name,
                        style = MaterialTheme.typography.headlineSmall,
                        modifier = Modifier.fillMaxWidth()
                            .combinedClickable(onLongClick = actionsOf(model, book)) { onPick(NoteScopeArg.Notebook(b.id)) }
                            .padding(start = 4.dp, top = 20.dp, bottom = 8.dp).testTag("book:${b.name}"),
                    )
                }
                item(key = "sections:${b.id}") {
                    Column(Modifier.clip(RoundedCornerShape(CARD)).background(hearthColours.fill)) {
                        for ((i, s) in b.sections.withIndex()) {
                            val on = (scope as? NoteScopeArg.Section)?.id == s.id
                            val section = NoteFolder(NoteFolderKind.SECTION, s.id, s.name)
                            FolderRow(R.drawable.ic_folder, sectionColour(s.color), s.name, model.sectionCounts[s.id] ?: 0, on, "folder:${s.name}", actionsOf(model, section)) {
                                onPick(NoteScopeArg.Section(s.id))
                            }
                            if (i < b.sections.lastIndex) HorizontalDivider(Modifier.padding(start = 56.dp), color = MaterialTheme.colorScheme.outlineVariant)
                        }
                    }
                }
            }
            // New note and Quick Note pinned to the home screen (NoteShortcuts).
            if (NoteShortcuts.canPin(context)) {
                item(key = "pin") {
                    Column(Modifier.padding(top = 24.dp).clip(RoundedCornerShape(CARD)).background(hearthColours.fill)) {
                        FolderRow(R.drawable.ic_compose, MaterialTheme.colorScheme.primary, stringResource(R.string.pin_new_note), null, false, "pin-new-note") {
                            NoteShortcuts.pin(context, quick = false)
                        }
                        HorizontalDivider(Modifier.padding(start = 56.dp), color = MaterialTheme.colorScheme.outlineVariant)
                        FolderRow(R.drawable.ic_quick_note, MaterialTheme.colorScheme.primary, stringResource(R.string.pin_quick_note), null, false, "pin-quick-note") {
                            NoteShortcuts.pin(context, quick = true)
                        }
                    }
                }
            }
        }
    }
    FolderDialogs(model)
}

/** A long press's sheet for [folder], or null when it allows nothing. */
private fun actionsOf(model: NotesModel, folder: NoteFolder): (() -> Unit)? =
    if (model.actions(folder).none) null else ({ model.editing = FolderEdit.Sheet(folder) })

/** A row of the folders or the tags. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
internal fun FolderRow(icon: Int, tint: Color, name: String, count: Int?, on: Boolean, tag: String, onLongClick: (() -> Unit)? = null, onClick: () -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 52.dp)
            .background(if (on) MaterialTheme.colorScheme.primaryContainer else Color.Transparent)
            .combinedClickable(onLongClick = onLongClick, onClick = onClick)
            .padding(horizontal = 16.dp)
            .testTag(tag),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Icon(painterResource(icon), null, Modifier.size(24.dp), tint = tint)
        Text(name, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (count != null) {
            Text(count.toString(), style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
            com.danvics.hearth.ui.Chevron()
        }
    }
}
