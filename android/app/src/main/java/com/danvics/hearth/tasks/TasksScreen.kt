package com.danvics.hearth.tasks

import android.text.format.DateFormat
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.OffsetMapping
import androidx.compose.ui.text.input.TransformedText
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.app.Timings
import com.danvics.hearth.core.QuickReading
import com.danvics.hearth.core.TaskGroup
import com.danvics.hearth.core.TaskGroupKind
import com.danvics.hearth.core.TaskListInfo
import com.danvics.hearth.core.TaskRow
import com.danvics.hearth.core.TaskSortArg
import com.danvics.hearth.core.TaskViewArg
import com.danvics.hearth.files.NameDialog
import com.danvics.hearth.ui.EmptyState
import com.danvics.hearth.ui.Gutter
import com.danvics.hearth.ui.HearthTopBar
import com.danvics.hearth.ui.hearthColours
import com.danvics.hearth.ui.hex
import java.time.LocalDate

/** The width of the views' pane beside a list on tablets. */
private val VIEWS_PANE = 280.dp

/** How far each level of subtasks is indented. */
private val LEVEL = 28.dp

/**
 * Tasks, native (Hearth's Tasks: the Inbox, Today, Upcoming, Important,
 * the lists and their sections; Todoist's quick add at the foot). Phones:
 * the view shown with the views over it from the bar's lists button,
 * opened over the shell from Home ([onBack] closes it). Tablets: the
 * views beside the view. A task opens in its sheet ([TaskSheet]).
 * [quickAsked] grows when the New task shortcut asks for the Inbox with
 * the keyboard in quick add.
 */
@Composable
fun TasksPlace(model: TasksModel, wide: Boolean, quickAsked: Int, onBack: (() -> Unit)?, onProblem: (String) -> Unit) {
    var views by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(model) { model.problem.collect(onProblem) }
    if (!wide) {
        if (views) {
            BackHandler { views = false }
            TaskViews(model, selected = null, onBack = { views = false }) { v -> pick(model, v); views = false }
        } else {
            TaskListScreen(model, quickAsked, onBack = onBack, onViews = { views = true })
        }
    } else {
        Row(Modifier.fillMaxSize().testTag("tasks-panes")) {
            Box(Modifier.width(VIEWS_PANE).fillMaxHeight()) { TaskViews(model, selected = model.view, onBack = null) { pick(model, it) } }
            VerticalDivider(color = MaterialTheme.colorScheme.outlineVariant)
            Box(Modifier.weight(1f).fillMaxHeight()) { TaskListScreen(model, quickAsked, onBack = null, onViews = null) }
        }
    }
    if (model.open != null) TaskSheet(model)
}

/** Shows [v], timing its first rows from the device (the list budget). */
private fun pick(model: TasksModel, v: TaskViewArg) {
    Timings.start(TasksModel.LIST_SPAN)
    model.show(v)
}

/**
 * The views and lists, as Hearth's side bar has them: Inbox, Today,
 * Upcoming, Important, All tasks, then the lists, each with its open
 * count. [selected] is marked (tablets).
 */
@Composable
fun TaskViews(model: TasksModel, selected: TaskViewArg?, onBack: (() -> Unit)?, onPick: (TaskViewArg) -> Unit) {
    val nav = model.nav
    Column(Modifier.fillMaxSize().testTag("task-views")) {
        HearthTopBar(stringResource(R.string.tasks), onBack = onBack)
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 16.dp)) {
            nav.inbox?.let { inbox ->
                item(key = "inbox") { ViewRow(R.drawable.ic_task_inbox, stringResource(R.string.inbox), inbox.openCount.toInt(), selected == TaskViewArg.List(inbox.id), "view:inbox") { onPick(TaskViewArg.List(inbox.id)) } }
            }
            item(key = "today") { ViewRow(R.drawable.ic_task_today, stringResource(R.string.today), nav.today.toInt(), selected == TaskViewArg.Today, "view:today") { onPick(TaskViewArg.Today) } }
            item(key = "upcoming") { ViewRow(R.drawable.ic_task_upcoming, stringResource(R.string.upcoming), nav.upcoming.toInt(), selected == TaskViewArg.Upcoming, "view:upcoming") { onPick(TaskViewArg.Upcoming) } }
            item(key = "important") { ViewRow(R.drawable.ic_task_flag, stringResource(R.string.important), nav.important.toInt(), selected == TaskViewArg.Important, "view:important") { onPick(TaskViewArg.Important) } }
            item(key = "all") { ViewRow(R.drawable.ic_checklist, stringResource(R.string.all_tasks), nav.all.toInt(), selected == TaskViewArg.All, "view:all") { onPick(TaskViewArg.All) } }
            val shown = nav.lists.filter { !it.hidden }
            if (shown.isNotEmpty()) {
                item(key = "lists") {
                    Text(stringResource(R.string.lists), style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(start = Gutter, top = 16.dp, bottom = 4.dp))
                }
            }
            for (l in shown) {
                item(key = "list:${l.id}") { ListRow(l, selected == TaskViewArg.List(l.id)) { onPick(TaskViewArg.List(l.id)) } }
            }
        }
    }
}

/** One view in [TaskViews]: its icon, name and open count. */
@Composable
private fun ViewRow(icon: Int, label: String, count: Int, on: Boolean, tag: String, onClick: () -> Unit) {
    PaneRow(on, tag, onClick, lead = {
        Icon(painterResource(icon), null, Modifier.size(24.dp), tint = if (on) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant)
    }, label = label, count = count)
}

/** A list in [TaskViews]: its colour's dot, name and open count. */
@Composable
private fun ListRow(l: TaskListInfo, on: Boolean, onClick: () -> Unit) {
    PaneRow(on, "view:list:${l.name}", onClick, lead = {
        Box(Modifier.size(24.dp), contentAlignment = Alignment.Center) { Box(Modifier.size(12.dp).background(listColour(l.color), CircleShape)) }
    }, label = l.name, count = l.openCount.toInt())
}

@Composable
private fun PaneRow(on: Boolean, tag: String, onClick: () -> Unit, lead: @Composable () -> Unit, label: String, count: Int) {
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 8.dp).heightIn(min = 52.dp)
            .background(if (on) hearthColours.fillStrong else Color.Transparent, RoundedCornerShape(12.dp))
            .clickable(onClick = onClick).padding(horizontal = 8.dp).testTag(tag),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        lead()
        Spacer(Modifier.width(16.dp))
        Text(label, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (count > 0) Text("$count", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** A list's colour, Hearth's blue when it has none. */
@Composable
fun listColour(c: String): Color = if (c.length == 7 && c.startsWith("#")) hex(c) else MaterialTheme.colorScheme.primary

/**
 * A view's tasks under their headings (Overdue and days, or a list's
 * sections), drawn from the device in the first frame, with quick add at
 * the foot. [onViews] opens the views (phones).
 */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
private fun TaskListScreen(model: TasksModel, quickAsked: Int, onBack: (() -> Unit)?, onViews: (() -> Unit)?) {
    val words = TaskText.Words(stringResource(R.string.today), stringResource(R.string.tomorrow), stringResource(R.string.yesterday))
    val title = when (val v = model.view) {
        TaskViewArg.Today -> words.today
        TaskViewArg.Upcoming -> stringResource(R.string.upcoming)
        TaskViewArg.Important -> stringResource(R.string.important)
        TaskViewArg.All -> stringResource(R.string.all_tasks)
        is TaskViewArg.List -> if (v.id == model.nav.inbox?.id) stringResource(R.string.inbox) else model.viewName.orEmpty()
    }
    val h24 = DateFormat.is24HourFormat(LocalContext.current)
    val today = LocalDate.now()
    var newSection by remember { mutableStateOf(false) }
    var renaming by remember { mutableStateOf<String?>(null) }
    // Each view opens at its top: one state for all would carry the
    // last view's scroll into the next (a short list opened at its foot).
    val rows = remember(model.view) { LazyListState() }
    // The list's foot stays in sight when the list gets shorter (the
    // keyboard coming back): a list at its end is kept at its end, so the
    // rows just added are not hidden behind the keyboard. Without this the
    // list keeps its first row and the last ones go below sight.
    LaunchedEffect(rows) {
        var height = 0
        var atEnd = false
        snapshotFlow { rows.layoutInfo.viewportSize.height to !rows.canScrollForward }.collect { (h, end) ->
            val shrank = height > 0 && h < height
            if (shrank && atEnd && !end) {
                rows.scrollToItem(rows.layoutInfo.totalItemsCount - 1)
                atEnd = true
            } else {
                atEnd = end
            }
            height = h
        }
    }
    // Each quick add's row checked once laid out, and scrolled to the
    // list's foot if it is not wholly in sight: the request made at Enter
    // reads the layout before the row and the keyboard's last move, so
    // it can fall short (a tablet's short list over the keyboard).
    LaunchedEffect(model.adds) {
        if (model.adds == 0) return@LaunchedEffect
        withFrameNanos { }
        val id = model.added ?: return@LaunchedEffect
        model.itemIndex(id)?.let { showWhole(rows, it) }
    }
    val list = model.view as? TaskViewArg.List
    val writable = list == null || (listOfNotNull(model.nav.inbox) + model.nav.lists).firstOrNull { it.id == list.id }?.writable != false

    // The tags as resource ids too, so the speed lane (uiautomator) finds
    // quick add by its id.
    Column(Modifier.fillMaxSize().semantics { testTagsAsResourceId = true }.testTag("tasks")) {
        HearthTopBar(title, onBack = onBack) {
            if (onViews != null) {
                IconButton(onClick = onViews, modifier = Modifier.testTag("task-views-open")) {
                    Icon(painterResource(R.drawable.ic_task_list), stringResource(R.string.lists))
                }
            }
            ViewMenu(model, canSections = list != null && writable, onNewSection = { newSection = true })
        }
        val groups = model.data.groups
        Box(Modifier.weight(1f)) {
            if (groups.isEmpty()) {
                EmptyState(R.drawable.ic_app_tasks, stringResource(R.string.no_tasks), modifier = Modifier.fillMaxSize().drawWithContent { drawContent(); Timings.end(TasksModel.LIST_SPAN) })
            } else {
                LazyColumn(
                    Modifier.fillMaxSize().drawWithContent { drawContent(); Timings.end(TasksModel.LIST_SPAN) }.testTag("task-rows"),
                    state = rows,
                    contentPadding = PaddingValues(bottom = 16.dp),
                ) {
                    for (g in groups) group(g, model, today, words, h24, model.added, writable, onRename = { renaming = it })
                }
            }
        }
        if (writable) QuickAdd(model, quickAsked, today, words) { id -> model.itemIndex(id)?.let { bringIntoSight(rows, it) } }
    }
    if (newSection) NameDialog(R.string.add_section, R.string.add, "", onDone = { model.addSection(it); newSection = false }, onDismiss = { newSection = false })
    renaming?.let { from -> NameDialog(R.string.rename, R.string.save, from, onDone = { model.renameSection(from, it); renaming = null }, onDismiss = { renaming = null }) }
}

/** The bar's More: the order, completed shown or not, a new section. */
@Composable
private fun ViewMenu(model: TasksModel, canSections: Boolean, onNewSection: () -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        IconButton(onClick = { open = true }, modifier = Modifier.testTag("tasks-more")) {
            Icon(painterResource(R.drawable.ic_more), stringResource(R.string.more))
        }
        DropdownMenu(open, onDismissRequest = { open = false }) {
            val sorts = listOf(
                TaskSortArg.MANUAL to R.string.sort_manual, TaskSortArg.DUE to R.string.sort_due,
                TaskSortArg.PRIORITY to R.string.sort_priority, TaskSortArg.TITLE to R.string.sort_title,
            )
            for ((s, label) in sorts) {
                DropdownMenuItem(
                    text = { Text(stringResource(label)) },
                    onClick = { open = false; model.sortBy(s) },
                    trailingIcon = { if (model.sort == s) Icon(painterResource(R.drawable.ic_check), null) },
                    modifier = Modifier.testTag("sort:$s"),
                )
            }
            DropdownMenuItem(
                text = { Text(stringResource(if (model.showDone) R.string.hide_completed else R.string.show_completed)) },
                onClick = { open = false; model.showFinished(!model.showDone) },
                modifier = Modifier.testTag("show-completed"),
            )
            if (canSections) {
                DropdownMenuItem(text = { Text(stringResource(R.string.add_section)) }, onClick = { open = false; onNewSection() }, modifier = Modifier.testTag("add-section"))
            }
        }
    }
}

/**
 * Scrolls so the item [index] (a task just added, below the rows in
 * sight when the keyboard is up) ends at the foot of the list, at the
 * next layout: no wait, so the frame that draws the new row is the one
 * after Enter (the quick add's span). Rows above or in sight stay put.
 */
private fun bringIntoSight(rows: LazyListState, index: Int) {
    val last = rows.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: return
    if (index <= last) return
    // The rows move up by as many items as the new one lies past the
    // last in sight, and one more: the last in sight may be cut off.
    rows.requestScrollToItem(rows.firstVisibleItemIndex + index - last + 1, rows.firstVisibleItemScrollOffset)
}

/** Scrolls the least that shows the item [index] whole, its foot at the
 *  list's foot when it lay below. */
private suspend fun showWhole(rows: LazyListState, index: Int) {
    fun item() = rows.layoutInfo.visibleItemsInfo.firstOrNull { it.index == index }
    if (item() == null) rows.scrollToItem(index)
    val row = item() ?: return
    val info = rows.layoutInfo
    val below = row.offset + row.size - (info.viewportEndOffset - info.afterContentPadding)
    val above = info.viewportStartOffset + info.beforeContentPadding - row.offset
    when {
        below > 0 && above < 0 -> rows.scrollBy(minOf(below, -above).toFloat())
        above > 0 -> rows.scrollBy(-above.toFloat())
    }
}

/** A heading (none for a plain group) and its rows. */
private fun LazyListScope.group(
    g: TaskGroup,
    model: TasksModel,
    today: LocalDate,
    words: TaskText.Words,
    h24: Boolean,
    added: String?,
    writable: Boolean,
    onRename: (String) -> Unit,
) {
    val kind = g.kind
    val name = when (kind) {
        TaskGroupKind.Plain -> null
        TaskGroupKind.Overdue -> "overdue"
        is TaskGroupKind.Day -> "day:${kind.dayOffset}"
        is TaskGroupKind.Section -> "section:${kind.name}"
    }
    if (name != null) {
        item(key = "head:$name", contentType = "head") {
            val text = when (kind) {
                TaskGroupKind.Overdue -> stringResource(R.string.overdue)
                is TaskGroupKind.Day -> TaskText.day(kind.dayOffset, today, words)
                is TaskGroupKind.Section -> kind.name
                TaskGroupKind.Plain -> ""
            }
            Row(Modifier.fillMaxWidth().padding(start = Gutter, top = 16.dp).heightIn(min = 40.dp).testTag("group:$text"), verticalAlignment = Alignment.CenterVertically) {
                Text(
                    text,
                    style = MaterialTheme.typography.titleMedium,
                    color = if (kind == TaskGroupKind.Overdue) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurface,
                    modifier = Modifier.weight(1f),
                )
                if (kind is TaskGroupKind.Section && writable) SectionMenu(kind.name, onRename = { onRename(kind.name) }, onRemove = { model.removeSection(kind.name) })
            }
        }
    }
    for (row in g.rows) {
        item(key = "task:${row.id}", contentType = "task") {
            TaskRowView(row, model, today, words, h24, showList = model.view !is TaskViewArg.List, added == row.id)
        }
    }
}

/** A section's own menu: rename it, or remove it (its tasks stay). */
@Composable
private fun SectionMenu(name: String, onRename: () -> Unit, onRemove: () -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        IconButton(onClick = { open = true }, modifier = Modifier.testTag("section-more:$name")) {
            Icon(painterResource(R.drawable.ic_more), stringResource(R.string.more), tint = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        DropdownMenu(open, onDismissRequest = { open = false }) {
            DropdownMenuItem(text = { Text(stringResource(R.string.rename)) }, onClick = { open = false; onRename() }, modifier = Modifier.testTag("section-rename"))
            DropdownMenuItem(text = { Text(stringResource(R.string.remove)) }, onClick = { open = false; onRemove() }, modifier = Modifier.testTag("section-remove"))
        }
    }
}

/** A level's colour on the check circle and the flag (none: the muted). */
@Composable
fun priorityColour(level: Int): Color = when (level) {
    1 -> MaterialTheme.colorScheme.error
    2 -> Color(0xFFE8710A)
    3 -> MaterialTheme.colorScheme.primary
    else -> MaterialTheme.colorScheme.onSurfaceVariant
}

/**
 * A task's row: its check circle (in its priority's colour), its title
 * (struck through when done), and a line with its due (red when late),
 * repeat, subtasks, list (outside a list's own view) and labels. A tap
 * opens its sheet. [fresh]: just added (its first drawing ends the quick
 * add's span).
 */
@Composable
private fun TaskRowView(row: TaskRow, model: TasksModel, today: LocalDate, words: TaskText.Words, h24: Boolean, showList: Boolean, fresh: Boolean) {
    val muted = MaterialTheme.colorScheme.onSurfaceVariant
    val done = stringResource(R.string.complete)
    val undone = stringResource(R.string.not_done)
    Row(
        Modifier.fillMaxWidth().heightIn(min = 56.dp)
            .clickable { model.openTask(row.id) }
            .padding(start = Gutter - 12.dp + LEVEL * row.depth.toInt(), end = Gutter)
            .then(if (fresh) Modifier.drawWithContent { drawContent(); QuickAddSpan.drawn() } else Modifier)
            .testTag("task:${row.summary}"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        IconButton(
            onClick = { model.complete(row, !row.done) },
            modifier = Modifier.testTag("check:${row.summary}").semantics { contentDescription = if (row.done) undone else done },
        ) {
            Icon(painterResource(if (row.done) R.drawable.ic_task_on else R.drawable.ic_task_off), null, Modifier.size(24.dp), tint = priorityColour(row.priority.toInt()))
        }
        Column(Modifier.weight(1f).padding(vertical = 8.dp)) {
            Text(
                row.summary,
                style = MaterialTheme.typography.bodyLarge,
                color = if (row.done) muted else MaterialTheme.colorScheme.onSurface,
                textDecoration = if (row.done) TextDecoration.LineThrough else null,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            val due = row.due
            val showsList = showList && row.listName.isNotEmpty()
            if (due != null || row.repeats || row.children > 0u || showsList || row.labels.isNotEmpty()) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    if (due != null) {
                        val c = if (due.overdue && !row.done) MaterialTheme.colorScheme.error else muted
                        Meta(R.drawable.ic_task_due, TaskText.due(due, today, words, h24 = h24), c)
                    }
                    if (row.repeats) Icon(painterResource(R.drawable.ic_task_repeat), null, Modifier.size(14.dp), tint = muted)
                    if (row.children > 0u) Meta(R.drawable.ic_task_subtasks, "${row.children - row.openChildren}/${row.children}", muted)
                    if (row.labels.isNotEmpty()) Meta(R.drawable.ic_task_label, row.labels.joinToString(", "), muted)
                    if (showsList) {
                        Spacer(Modifier.weight(1f))
                        Text(row.listName, style = MaterialTheme.typography.bodySmall, color = muted, maxLines = 1)
                        Box(Modifier.size(8.dp).background(listColour(row.listColor), CircleShape))
                    }
                }
            }
        }
    }
}

/** A small icon and its words on a row's second line. */
@Composable
private fun Meta(icon: Int, text: String, colour: Color) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Icon(painterResource(icon), null, Modifier.size(14.dp), tint = colour)
        Spacer(Modifier.width(4.dp))
        Text(text, style = MaterialTheme.typography.bodySmall, color = colour, maxLines = 1)
    }
}

/**
 * Quick add, Todoist's: one line ("Pay rent tomorrow 9am #Home p1"), the
 * words Hearth read highlighted as typed and what they set shown under
 * it; Enter (or send) adds the task to the view at once and keeps the
 * keyboard for the next. [quickAsked] growing puts the caret in it.
 */
@Composable
private fun QuickAdd(model: TasksModel, quickAsked: Int, today: LocalDate, words: TaskText.Words, onAdded: (String) -> Unit) {
    val focus = remember { FocusRequester() }
    LaunchedEffect(quickAsked) { if (quickAsked > 0) runCatching { focus.requestFocus() } }
    val highlight = MaterialTheme.colorScheme.primary
    val reading = model.reading
    // Added, the caret stays for the next one (Todoist's way: several
    // in a row without tapping the field again).
    val add: () -> Unit = {
        QuickAddSpan.begin()
        model.add()?.let(onAdded)
        runCatching { focus.requestFocus() }
    }
    Column(Modifier.fillMaxWidth().navigationBarsPadding().imePadding().padding(horizontal = 12.dp, vertical = 8.dp)) {
        if (reading != null && reading.text == model.quick) ReadingLine(model, reading, today, words)
        Row(verticalAlignment = Alignment.CenterVertically) {
            TextField(
                value = model.quick,
                onValueChange = model::typed,
                modifier = Modifier.weight(1f).focusRequester(focus).testTag("quick-add"),
                placeholder = { Text(stringResource(R.string.add_task)) },
                leadingIcon = { Icon(painterResource(R.drawable.ic_add), null) },
                singleLine = true,
                shape = RoundedCornerShape(28.dp),
                colors = TextFieldDefaults.colors(
                    focusedContainerColor = hearthColours.fill, unfocusedContainerColor = hearthColours.fill,
                    focusedIndicatorColor = Color.Transparent, unfocusedIndicatorColor = Color.Transparent,
                ),
                visualTransformation = Highlight(TaskText.spans(model.quick, reading), SpanStyle(color = highlight, background = highlight.copy(alpha = 0.12f))),
                keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, imeAction = ImeAction.Done),
                keyboardActions = KeyboardActions(onDone = { add() }),
            )
            if (model.quick.isNotBlank()) {
                IconButton(onClick = add, modifier = Modifier.testTag("quick-send")) {
                    Icon(painterResource(R.drawable.ic_send), stringResource(R.string.add), tint = MaterialTheme.colorScheme.primary)
                }
            }
        }
    }
}

/** What Hearth read in the line: the due, repeat, list, section,
 *  priority and labels it sets. */
@Composable
private fun ReadingLine(model: TasksModel, r: QuickReading, today: LocalDate, words: TaskText.Words) {
    val muted = MaterialTheme.colorScheme.onSurfaceVariant
    val h24 = DateFormat.is24HourFormat(LocalContext.current)
    Row(
        Modifier.fillMaxWidth().padding(start = 16.dp, bottom = 6.dp).testTag("quick-reading"),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        r.due?.let { Meta(R.drawable.ic_task_due, TaskText.due(it, today, words, h24 = h24), MaterialTheme.colorScheme.primary) }
        if (r.rrule.isNotEmpty()) Icon(painterResource(R.drawable.ic_task_repeat), null, Modifier.size(14.dp), tint = MaterialTheme.colorScheme.primary)
        val here = (model.view as? TaskViewArg.List)?.id
        if (r.list != here && r.list != 0L) model.listName(r.list)?.let { Meta(R.drawable.ic_task_list, if (r.section.isEmpty()) it else "$it / ${r.section}", muted) }
        else if (r.section.isNotEmpty()) Meta(R.drawable.ic_task_list, r.section, muted)
        r.priority?.let { p ->
            val level = TaskText.level(p)
            if (level > 0) Meta(R.drawable.ic_task_flag_on, "P$level", priorityColour(level))
        }
        if (r.labels.isNotEmpty()) Meta(R.drawable.ic_task_label, r.labels.joinToString(", "), muted)
    }
}

/** Colours the ranges Hearth read (UTF-16 offsets, as Kotlin strings
 *  count), leaving the text and its offsets as they are. */
private class Highlight(val ranges: List<IntRange>, val style: SpanStyle) : VisualTransformation {
    override fun filter(text: AnnotatedString): TransformedText {
        if (ranges.isEmpty()) return TransformedText(text, OffsetMapping.Identity)
        val b = AnnotatedString.Builder(text)
        for (r in ranges) if (r.last < text.length) b.addStyle(style, r.first, r.last + 1)
        return TransformedText(b.toAnnotatedString(), OffsetMapping.Identity)
    }

    override fun equals(other: Any?) = other is Highlight && other.ranges == ranges && other.style == style
    override fun hashCode() = ranges.hashCode() * 31 + style.hashCode()
}

/**
 * Quick add's two times, logged as the speed lane reads them
 * (`hearth.timing`): Enter to the frame that draws the new row
 * (`tasks-quick-add`, including the wait for that frame's vsync), and
 * the work done for it inside that frame (`tasks-quick-add-work`: from
 * the later of Enter and the frame's vsync to the row drawn), which must
 * fit in a frame.
 */
object QuickAddSpan {
    private var start = 0L
    private var frame = 0L

    fun begin() {
        start = System.nanoTime()
        frame = 0L
        android.view.Choreographer.getInstance().postFrameCallback { vsync -> if (frame == 0L) frame = vsync }
    }

    fun drawn() {
        val s = start
        if (s == 0L) return
        start = 0L
        val now = System.nanoTime()
        val from = maxOf(s, frame)
        android.util.Log.i("hearth.timing", "${TasksModel.QUICK_SPAN} ${"%.1f".format((now - s) / 1e6)}")
        android.util.Log.i("hearth.timing", "${TasksModel.QUICK_SPAN}-work ${"%.1f".format((now - from) / 1e6)}")
    }
}

/** Home's row for Tasks (phones): the name, today's open count, and a
 *  chevron; a tap opens Tasks. */
@Composable
fun TasksEntry(model: TasksModel, onOpen: () -> Unit) {
    com.danvics.hearth.ui.NavRow(R.drawable.ic_app_tasks, stringResource(R.string.tasks), "home-tasks", trailing = {
        val today = model.nav.today.toInt()
        if (today > 0) Text("$today", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(end = 8.dp))
        com.danvics.hearth.ui.Chevron()
    }, onClick = onOpen)
}
