package com.danvics.hearth.tasks

import android.text.format.DateFormat
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.app.Timings
import com.danvics.hearth.core.TaskGroup
import com.danvics.hearth.core.TaskGroupKind
import com.danvics.hearth.core.TaskSortArg
import com.danvics.hearth.core.TaskViewArg
import com.danvics.hearth.files.NameDialog
import com.danvics.hearth.ui.Gutter
import com.danvics.hearth.ui.HearthTopBar
import com.danvics.hearth.ui.hearthColours
import kotlinx.coroutines.flow.collectLatest
import java.time.LocalDate
import java.util.Locale

/** The width of the views' pane beside a list on tablets. */
private val VIEWS_PANE = 280.dp

/** The open task's pane at the end of a wide tablet. */
private val TASK_PANE = 360.dp

/** The room (views, list and task) from which the task has a pane. */
private val THREE_PANES = 960.dp

/** The widest a list is drawn: past this its rows are hard to follow. */
private val LIST_WIDTH = 720.dp

/** The items of the list before its first heading: [Header]. */
private const val HEADER_ITEMS = 1

/**
 * Tasks, native (Hearth's Tasks: the Inbox, Today, Upcoming, Important,
 * the lists and their sections; Todoist's quick add at the foot). Phones:
 * the view shown, the others a tap away as chips under its title and in
 * the bar's Lists, opened over the shell from Home ([onBack] closes it).
 * Tablets: the views beside the view, and the open task beside both when
 * there is room; elsewhere a task opens in its sheet ([TaskSheet]).
 * [quickAsked] grows when the New task shortcut asks for the Inbox with
 * the keyboard in quick add.
 */
@Composable
fun TasksPlace(model: TasksModel, access: TasksAccess, wide: Boolean, quickAsked: Int, onBack: (() -> Unit)?, onProblem: (String) -> Unit) {
    LaunchedEffect(model) { model.problem.collect(onProblem) }
    var otherApp by rememberSaveable { mutableStateOf(false) }
    if (otherApp) OtherAppSheet(access) { otherApp = false }
    val onOtherApp = { otherApp = true }
    if (!wide) {
        var views by rememberSaveable { mutableStateOf(false) }
        TaskListScreen(model, quickAsked, onBack = onBack, onViews = { views = true }, onOtherApp)
        if (views) ViewsSheet(model, onDismiss = { views = false }) { v -> pick(model, v); views = false }
        if (model.open != null) TaskSheet(model)
        return
    }
    BoxWithConstraints(Modifier.fillMaxSize().testTag("tasks-panes")) {
        val threePanes = maxWidth >= THREE_PANES
        Row(Modifier.fillMaxSize()) {
            Column(Modifier.width(VIEWS_PANE).fillMaxHeight()) {
                HearthTopBar(stringResource(R.string.tasks))
                TaskViews(model) { pick(model, it) }
            }
            VerticalDivider(color = MaterialTheme.colorScheme.outlineVariant)
            Box(Modifier.weight(1f).fillMaxHeight(), contentAlignment = Alignment.TopCenter) {
                TaskListScreen(model, quickAsked, onBack = null, onViews = null, onOtherApp)
            }
            if (threePanes && model.open != null) {
                BackHandler { model.openTask(null) }
                VerticalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                TaskPane(model, Modifier.width(TASK_PANE).fillMaxHeight())
            }
        }
        if (!threePanes && model.open != null) TaskSheet(model)
    }
}

/** Shows [v], timing its first rows from the device (the list budget). */
private fun pick(model: TasksModel, v: TaskViewArg) {
    Timings.start(TasksModel.LIST_SPAN)
    model.show(v)
}

/** The shown view's name. */
@Composable
private fun viewTitle(model: TasksModel): String = when (val v = model.view) {
    TaskViewArg.Today -> stringResource(R.string.today)
    TaskViewArg.Upcoming -> stringResource(R.string.upcoming)
    TaskViewArg.Important -> stringResource(R.string.important)
    TaskViewArg.All -> stringResource(R.string.all_tasks)
    is TaskViewArg.List -> if (v.id == model.nav.inbox?.id) stringResource(R.string.inbox) else model.viewName.orEmpty()
}

/**
 * A view's tasks under their headings (Overdue and days, or a list's
 * sections), drawn from the device in the first frame, with quick add at
 * the foot. The view's name, its day and how much is left head the list
 * and scroll with it; the bar then takes the name. [onViews] opens the
 * views (phones, which also have them as chips).
 */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
private fun TaskListScreen(model: TasksModel, quickAsked: Int, onBack: (() -> Unit)?, onViews: (() -> Unit)?, onOtherApp: () -> Unit) {
    val words = TaskText.Words(stringResource(R.string.today), stringResource(R.string.tomorrow), stringResource(R.string.yesterday))
    val title = viewTitle(model)
    val h24 = DateFormat.is24HourFormat(LocalContext.current)
    val today = LocalDate.now()
    var newSection by remember { mutableStateOf(false) }
    var renaming by remember { mutableStateOf<String?>(null) }
    // Each view opens at its top: one state for all would carry the
    // last view's scroll into the next (a short list opened at its foot).
    val rows = remember(model.view) { LazyListState() }
    val chips = rememberLazyListState()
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
        model.itemIndex(id)?.let { showWhole(rows, it + HEADER_ITEMS) }
    }
    val list = model.view as? TaskViewArg.List
    val writable = list == null || model.writable(list.id)
    val scrolled by remember(rows) { derivedStateOf { rows.firstVisibleItemIndex >= HEADER_ITEMS } }
    val undos = remember { SnackbarHostState() }
    UndoBar(model, undos, today, words)
    // A task opened: the keyboard goes (beside the list it would cover the
    // task's fields), and what could be undone before is past.
    val focus = LocalFocusManager.current
    LaunchedEffect(model.opens) {
        if (model.open == null) return@LaunchedEffect
        focus.clearFocus()
        undos.currentSnackbarData?.dismiss()
    }

    // The tags as resource ids too, so the speed lane (uiautomator) finds
    // quick add by its id.
    Column(Modifier.widthIn(max = LIST_WIDTH).fillMaxSize().semantics { testTagsAsResourceId = true }.testTag("tasks")) {
        HearthTopBar(if (scrolled) title else "", onBack = onBack) {
            if (onViews != null) {
                TextButton(onClick = onViews, modifier = Modifier.testTag("task-views-open")) {
                    Icon(painterResource(R.drawable.ic_task_list), null, Modifier.size(20.dp))
                    Spacer(Modifier.width(8.dp))
                    Text(stringResource(R.string.lists), maxLines = 1)
                }
            }
            ViewMenu(model, canSections = list != null && writable, onNewSection = { newSection = true }, onOtherApp)
        }
        Box(Modifier.weight(1f)) {
            LazyColumn(
                Modifier.fillMaxSize().drawWithContent { drawContent(); Timings.end(TasksModel.LIST_SPAN) }.testTag("task-rows"),
                state = rows,
                contentPadding = PaddingValues(bottom = 16.dp),
            ) {
                item(key = "header", contentType = "header") {
                    Column {
                        Header(model, title, today)
                        if (onViews != null) ViewChips(model, chips) { pick(model, it) }
                    }
                }
                val groups = model.data.groups
                if (groups.isEmpty()) item(key = "none", contentType = "none") { NoTasks(model) }
                for (g in groups) group(g, model, today, words, h24, writable, onRename = { renaming = it })
            }
        }
        // Between the list and quick add, not over the list: it hides no task.
        SnackbarHost(undos, Modifier.align(Alignment.CenterHorizontally))
        if (writable) QuickAdd(model, if (list != null) title else null, quickAsked, today, words) { id -> model.itemIndex(id)?.let { bringIntoSight(rows, it + HEADER_ITEMS) } }
    }
    if (newSection) NameDialog(R.string.add_section, R.string.add, "", onDone = { model.addSection(it); newSection = false }, onDismiss = { newSection = false })
    renaming?.let { from -> NameDialog(R.string.rename, R.string.save, from, onDone = { model.renameSection(from, it); renaming = null }, onDismiss = { renaming = null }) }
}

/** What was just done to a task, with Undo; the next change's takes its
 *  place at once, so quick ticks never queue up behind each other. */
@Composable
private fun UndoBar(model: TasksModel, bar: SnackbarHostState, today: LocalDate, words: TaskText.Words) {
    val undo = stringResource(R.string.undo)
    val completed = stringResource(R.string.task_completed)
    val moved = stringResource(R.string.task_moved_to)
    LaunchedEffect(model) {
        model.undoable.collectLatest { u ->
            val text = when (val k = u.kind) {
                TasksModel.Undoable.Kind.Completed -> completed
                is TasksModel.Undoable.Kind.Moved -> moved.format(TaskText.day(k.offset, today, words))
            }
            if (bar.showSnackbar(text, undo, duration = SnackbarDuration.Short) == SnackbarResult.ActionPerformed) model.undo(u)
        }
    }
}

/** How the phone writes a weekday and date in full: asked of the system
 *  once, not at every opening. */
private val headerPattern by lazy { DateFormat.getBestDateTimePattern(Locale.getDefault(), "EEEEdMMMM") }

/**
 * The view's name large, with a line under it: Today's date, and how many
 * are left. Today also has a ring that closes as the day's tasks are
 * done.
 */
@Composable
private fun Header(model: TasksModel, title: String, today: LocalDate) {
    val nav = model.nav
    val view = model.view
    val left = when (view) {
        TaskViewArg.Today -> nav.today
        TaskViewArg.Upcoming -> nav.upcoming
        TaskViewArg.Important -> nav.important
        TaskViewArg.All -> nav.all
        is TaskViewArg.List -> model.list(view.id)?.openCount ?: 0u
    }.toInt()
    val date = if (view == TaskViewArg.Today) TaskText.date(today, headerPattern) else null
    val line = listOfNotNull(date, if (left > 0) stringResource(R.string.tasks_left, left) else null).joinToString(" · ")
    Row(
        Modifier.fillMaxWidth().padding(start = Gutter, end = Gutter, bottom = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Column(Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                // A list's own colour beside its name (the Inbox has its icon elsewhere, not a colour of the person's).
                val colour = (view as? TaskViewArg.List)?.takeIf { it.id != nav.inbox?.id }?.let { model.list(it.id)?.color }
                if (colour != null) Box(Modifier.size(14.dp).background(listColour(colour), CircleShape))
                Text(title, style = MaterialTheme.typography.displaySmall, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.semantics { heading() }.testTag("tasks-title"))
            }
            if (line.isNotEmpty()) Text(line, style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.testTag("tasks-line"))
        }
        if (view == TaskViewArg.Today && left > 0) DayRing(nav.doneToday.toInt(), nav.doneToday.toInt() + left)
    }
}

/** How far the day has come: [done] of [of], in a ring that closes. */
@Composable
private fun DayRing(done: Int, of: Int) {
    val says = stringResource(R.string.tasks_done_of, done, of)
    Box(Modifier.size(56.dp).clearAndSetSemantics { contentDescription = says }.testTag("tasks-ring"), contentAlignment = Alignment.Center) {
        CircularProgressIndicator(
            progress = { done.toFloat() / of },
            modifier = Modifier.fillMaxSize(),
            color = hearthColours.ok,
            strokeWidth = 5.dp,
            trackColor = hearthColours.fillStrong,
        )
        // Sized to the ring, not the font scale, as the avatar's initials.
        Text("$done/$of", style = MaterialTheme.typography.labelLarge, fontSize = with(LocalDensity.current) { 14.dp.toSp() }, maxLines = 1)
    }
}

/** A view with nothing in it: All done when the day's tasks were, else
 *  that there are none. */
@Composable
private fun NoTasks(model: TasksModel) {
    val done = if (model.view == TaskViewArg.Today) model.nav.doneToday.toInt() else 0
    // Its own height, never the screen's: over a keyboard its words would be cut.
    Column(Modifier.fillMaxWidth().padding(horizontal = 24.dp, vertical = 32.dp).testTag("tasks-none"), horizontalAlignment = Alignment.CenterHorizontally) {
        Box(Modifier.size(96.dp).background(if (done > 0) hearthColours.ok.copy(alpha = 0.12f) else hearthColours.fill, CircleShape), contentAlignment = Alignment.Center) {
            Icon(
                painterResource(if (done > 0) R.drawable.ic_check else R.drawable.ic_app_tasks), null, Modifier.size(44.dp),
                tint = if (done > 0) hearthColours.ok else MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        Spacer(Modifier.size(16.dp))
        Text(stringResource(if (done > 0) R.string.all_done else R.string.no_tasks), style = MaterialTheme.typography.titleLarge)
        if (done > 0) Text(stringResource(R.string.tasks_done_today, done), style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** The bar's More: the order, completed shown or not, a new section. */
@Composable
private fun ViewMenu(model: TasksModel, canSections: Boolean, onNewSection: () -> Unit, onOtherApp: () -> Unit) {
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
            HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
            DropdownMenuItem(text = { Text(stringResource(R.string.other_tasks_app)) }, onClick = { open = false; onOtherApp() }, modifier = Modifier.testTag("tasks-other-app"))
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

/** The corners of a card's rows: round at the card's ends, slight between
 *  (Android's own grouped lists). */
private fun cardShape(first: Boolean, last: Boolean): RoundedCornerShape {
    val top = if (first) 20.dp else 4.dp
    val foot = if (last) 20.dp else 4.dp
    return RoundedCornerShape(topStart = top, topEnd = top, bottomStart = foot, bottomEnd = foot)
}

/** A heading (none for a plain group) and its rows as one card. */
private fun LazyListScope.group(
    g: TaskGroup,
    model: TasksModel,
    today: LocalDate,
    words: TaskText.Words,
    h24: Boolean,
    writable: Boolean,
    onRename: (String) -> Unit,
) {
    val kind = g.kind
    val name = TasksModel.headName(kind)
    val folded = name != null && model.isFolded(name)
    if (name != null) {
        item(key = "head:$name", contentType = "head") {
            Heading(g, today, words, folded, onFold = { model.fold(name) }) {
                when {
                    kind == TaskGroupKind.Overdue && !folded -> MoveToToday { model.reschedule(g.rows.filter { it.due?.overdue == true && model.writable(it.list) }, 0) }
                    kind is TaskGroupKind.Section && writable -> SectionMenu(kind.name, onRename = { onRename(kind.name) }, onRemove = { model.removeSection(kind.name) })
                }
            }
        }
    }
    if (folded) return
    // Today's own view with nothing overdue has no heading; its title says
    // the day all the same.
    val head = when {
        kind is TaskGroupKind.Day -> kind.dayOffset
        kind == TaskGroupKind.Plain && model.view == TaskViewArg.Today -> 0
        else -> null
    }
    g.rows.forEachIndexed { i, row ->
        item(key = "task:${row.id}", contentType = "task") {
            SwipeTask(
                row, model, RowSetting(today, words, h24, head, showList = model.view !is TaskViewArg.List, model.writable(row.list)), cardShape(i == 0, i == g.rows.lastIndex), fresh = model.added == row.id,
                // A row leaving lets the others close up; one arriving is
                // there at once (quick add's frame).
                modifier = Modifier.animateItem(fadeInSpec = null).padding(start = 12.dp, end = 12.dp, top = if (i == 0 && name == null) 16.dp else 0.dp, bottom = 2.dp),
            )
        }
    }
}

/** Overdue's action: every task under it due today instead. Its words, or
 *  at the large text sizes its icon, so the heading keeps its line. */
@Composable
private fun MoveToToday(onClick: () -> Unit) {
    val label = stringResource(R.string.move_to_today)
    if (LocalDensity.current.fontScale > 1.3f) {
        IconButton(onClick, Modifier.testTag("overdue-today")) { Icon(painterResource(R.drawable.ic_task_postpone), label, tint = MaterialTheme.colorScheme.primary) }
    } else {
        TextButton(onClick, Modifier.testTag("overdue-today")) { Text(label) }
    }
}

/** A group's heading: what it is (and a day's date), how many are open,
 *  its [action]; a tap folds its rows away or brings them back. */
@Composable
private fun Heading(g: TaskGroup, today: LocalDate, words: TaskText.Words, folded: Boolean, onFold: () -> Unit, action: @Composable () -> Unit) {
    val kind = g.kind
    val text = when (kind) {
        TaskGroupKind.Overdue -> stringResource(R.string.overdue)
        is TaskGroupKind.Day -> TaskText.day(kind.dayOffset, today, words)
        is TaskGroupKind.Section -> kind.name
        TaskGroupKind.Plain -> ""
    }
    val muted = MaterialTheme.colorScheme.onSurfaceVariant
    Row(
        Modifier.fillMaxWidth().padding(top = 12.dp).heightIn(min = 48.dp).clickable(onClick = onFold).padding(start = Gutter, end = 4.dp).testTag("group:$text"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Icon(painterResource(R.drawable.ic_chevron_down), null, Modifier.size(16.dp).rotate(if (folded) -90f else 0f), tint = muted)
            Text(text, style = MaterialTheme.typography.titleMedium, color = if (kind == TaskGroupKind.Overdue) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurface, modifier = Modifier.weight(1f, fill = false).semantics { heading() })
            if (g.openCount > 0u) Text("${g.openCount}", style = MaterialTheme.typography.bodyMedium, color = muted)
            // A day within the week is named; its date follows.
            if (kind is TaskGroupKind.Day && kind.dayOffset in 1..6) {
                Text(TaskText.date(today.plusDays(kind.dayOffset.toLong()), "d MMM"), style = MaterialTheme.typography.bodyMedium, color = muted, maxLines = 1)
            }
        }
        action()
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
