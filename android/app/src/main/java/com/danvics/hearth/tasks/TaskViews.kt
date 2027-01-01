package com.danvics.hearth.tasks

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.core.TaskListInfo
import com.danvics.hearth.core.TaskViewArg
import com.danvics.hearth.core.TasksNav
import com.danvics.hearth.ui.Gutter
import com.danvics.hearth.ui.hearthColours
import com.danvics.hearth.ui.hex
import com.danvics.hearth.ui.tagsAsIds

/** One place Tasks can show: a view with its icon, or a list with its
 *  colour. [tag] names it in tests. */
private class Place(val view: TaskViewArg, val name: String, val count: Int, val tag: String, val icon: Int?, val colour: Color?)

/** The views as Hearth's side bar has them, those the device knows. */
@Composable
private fun views(nav: TasksNav): List<Place> = listOfNotNull(
    nav.inbox?.let { Place(TaskViewArg.List(it.id), stringResource(R.string.inbox), it.openCount.toInt(), "inbox", R.drawable.ic_task_inbox, null) },
    Place(TaskViewArg.Today, stringResource(R.string.today), nav.today.toInt(), "today", R.drawable.ic_task_today, null),
    Place(TaskViewArg.Upcoming, stringResource(R.string.upcoming), nav.upcoming.toInt(), "upcoming", R.drawable.ic_task_upcoming, null),
    Place(TaskViewArg.Important, stringResource(R.string.important), nav.important.toInt(), "important", R.drawable.ic_task_flag, null),
    Place(TaskViewArg.All, stringResource(R.string.all_tasks), nav.all.toInt(), "all", R.drawable.ic_checklist, null),
)

/** The lists not hidden, in Hearth's order. */
@Composable
private fun lists(nav: TasksNav): List<Place> = nav.lists.filter { !it.hidden }.map { l: TaskListInfo ->
    Place(TaskViewArg.List(l.id), l.name, l.openCount.toInt(), "list:${l.name}", null, listColour(l.color))
}

/** A place's icon, or its list's colour as a dot. */
@Composable
private fun Mark(p: Place, on: Boolean, size: Int) {
    Box(Modifier.size(size.dp), contentAlignment = Alignment.Center) {
        if (p.icon != null) Icon(painterResource(p.icon), null, Modifier.size(size.dp), tint = if (on) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant)
        else Box(Modifier.size((size / 2).dp).background(p.colour ?: Color.Transparent, CircleShape))
    }
}

/**
 * The views and lists as chips in one line that scrolls sideways, each
 * with its open count: what is one tap from any other on a phone.
 */
@Composable
fun ViewChips(model: TasksModel, state: LazyListState, onPick: (TaskViewArg) -> Unit) {
    val views = views(model.nav)
    // Today first (what Tasks opens on), All at the end of everything.
    val all = views.filter { it.view == TaskViewArg.Today } + views.filter { it.view != TaskViewArg.Today && it.view != TaskViewArg.All } +
        lists(model.nav) + views.filter { it.view == TaskViewArg.All }
    // The view shown keeps its chip in sight, whichever way it was picked.
    val at = all.indexOfFirst { it.view == model.view }
    LaunchedEffect(at) {
        val row = state.layoutInfo
        val chip = row.visibleItemsInfo.firstOrNull { it.index == at }
        if (at >= 0 && (chip == null || chip.offset < 0 || chip.offset + chip.size > row.viewportEndOffset)) state.scrollToItem(at)
    }
    LazyRow(
        Modifier.fillMaxWidth().testTag("view-chips"),
        state = state,
        contentPadding = PaddingValues(horizontal = Gutter),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        items(all, key = { it.tag }) { p ->
            val on = p.view == model.view
            val colour = if (on) MaterialTheme.colorScheme.onPrimaryContainer else MaterialTheme.colorScheme.onSurfaceVariant
            // Drawn plainly rather than as Material's FilterChip, whose
            // surface and animated colours cost the opening frame: 32 dp
            // to see, 48 dp to touch.
            Box(
                Modifier.heightIn(min = 48.dp).selectable(on, interactionSource = null, indication = null, role = Role.Tab) { onPick(p.view) }.testTag("chip:${p.tag}"),
                contentAlignment = Alignment.Center,
            ) {
                Row(
                    Modifier.background(if (on) MaterialTheme.colorScheme.primaryContainer else hearthColours.fill, CircleShape).heightIn(min = 32.dp).padding(start = 10.dp, end = 14.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Mark(p, on, 18)
                    Text(p.name, style = MaterialTheme.typography.labelLarge, color = colour, maxLines = 1)
                    if (p.count > 0) Text("${p.count}", style = MaterialTheme.typography.labelLarge, color = colour)
                }
            }
        }
    }
}

/** The views and lists over the list (phones), from the bar's Lists. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ViewsSheet(model: TasksModel, onDismiss: () -> Unit, onPick: (TaskViewArg) -> Unit) {
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = MaterialTheme.colorScheme.surfaceContainer,
    ) { TaskViews(model, Modifier.tagsAsIds(), onPick) }
}

/**
 * The views and lists, as Hearth's side bar has them: Inbox, Today,
 * Upcoming, Important, All tasks, then the lists, each with its open
 * count; the one shown is marked.
 */
@Composable
fun TaskViews(model: TasksModel, modifier: Modifier = Modifier, onPick: (TaskViewArg) -> Unit) {
    val views = views(model.nav)
    val lists = lists(model.nav)
    LazyColumn(modifier.testTag("task-views"), contentPadding = PaddingValues(bottom = 16.dp)) {
        items(views, key = { it.tag }) { PlaceRow(it, it.view == model.view, onPick) }
        if (lists.isNotEmpty()) {
            item(key = "lists") {
                Text(stringResource(R.string.lists), style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(start = Gutter, top = 16.dp, bottom = 4.dp))
            }
        }
        items(lists, key = { it.tag }) { PlaceRow(it, it.view == model.view, onPick) }
    }
}

/** One place in [TaskViews]: its mark, name and open count. */
@Composable
private fun PlaceRow(p: Place, on: Boolean, onPick: (TaskViewArg) -> Unit) {
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 8.dp).heightIn(min = 52.dp)
            .background(if (on) MaterialTheme.colorScheme.primaryContainer else Color.Transparent, RoundedCornerShape(12.dp))
            .clickable { onPick(p.view) }.padding(horizontal = 8.dp).testTag("view:${p.tag}"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Mark(p, on, 24)
        Spacer(Modifier.width(16.dp))
        val colour = if (on) MaterialTheme.colorScheme.onPrimaryContainer else MaterialTheme.colorScheme.onSurface
        Text(p.name, style = MaterialTheme.typography.bodyLarge, color = colour, modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (p.count > 0) Text("${p.count}", style = MaterialTheme.typography.bodyMedium, color = if (on) colour else MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** A list's colour, Hearth's blue when it has none. */
@Composable
fun listColour(c: String): Color = if (c.length == 7 && c.startsWith("#")) hex(c) else MaterialTheme.colorScheme.primary
