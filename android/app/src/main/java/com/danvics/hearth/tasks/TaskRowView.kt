package com.danvics.hearth.tasks

import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SwipeToDismissBox
import androidx.compose.material3.SwipeToDismissBoxValue
import androidx.compose.material3.Text
import androidx.compose.material3.rememberSwipeToDismissBoxState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.scale
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.core.TaskRow
import com.danvics.hearth.ui.Gutter
import com.danvics.hearth.ui.hearthColours
import java.time.LocalDate

/** How far each level of subtasks is indented. */
private val LEVEL = 28.dp

/** Where and when a row is drawn: what its second line leaves out. Equal
 *  ones are the same to Compose, so a row that did not change is not drawn
 *  again when another is added. */
@Immutable
data class RowSetting(
    val today: LocalDate,
    val words: TaskText.Words,
    val h24: Boolean,
    /** The day its heading names, from today (null: none). */
    val head: Int?,
    /** Its list is named (outside a list's own view). */
    val showList: Boolean,
    /** The person may change it. */
    val writable: Boolean,
)

/** A level's colour on the tick's ring and the flag (none: the muted). */
@Composable
fun priorityColour(level: Int): Color = when (level) {
    1 -> MaterialTheme.colorScheme.error
    2 -> Color(0xFFE8710A)
    3 -> MaterialTheme.colorScheme.primary
    else -> MaterialTheme.colorScheme.onSurfaceVariant
}

/** A level's name. */
fun priorityName(level: Int): Int = when (level) {
    1 -> R.string.priority_high
    2 -> R.string.priority_medium
    3 -> R.string.priority_low
    else -> R.string.priority_none
}

/**
 * A task's tick: a ring in its priority's colour, faintly filled when it
 * has one; done, a green round with a check that springs in. The phone
 * gives a small tap under the finger as it is ticked.
 */
@Composable
fun Tick(done: Boolean, priority: Int, enabled: Boolean, tag: String, size: Dp = 24.dp, onTick: (Boolean) -> Unit) {
    val haptics = LocalHapticFeedback.current
    val label = stringResource(if (done) R.string.not_done else R.string.complete)
    val ring = priorityColour(priority)
    val grown by animateFloatAsState(if (done) 1f else 0f, spring(Spring.DampingRatioMediumBouncy, Spring.StiffnessMedium), label = "tick")
    IconButton(
        onClick = {
            if (!done) haptics.performHapticFeedback(HapticFeedbackType.Confirm)
            onTick(!done)
        },
        enabled = enabled,
        modifier = Modifier.testTag(tag).semantics { contentDescription = label },
    ) {
        Box(
            Modifier.size(size).background(if (priority > 0 && !done) ring.copy(alpha = 0.12f) else Color.Transparent, CircleShape)
                .border(2.dp, if (done) hearthColours.ok else ring, CircleShape),
            contentAlignment = Alignment.Center,
        ) {
            if (done || grown > 0f) {
                Box(Modifier.scale(grown).size(size).background(hearthColours.ok, CircleShape), contentAlignment = Alignment.Center) {
                    Icon(painterResource(R.drawable.ic_check), null, Modifier.size(size * 0.7f), tint = MaterialTheme.colorScheme.surface)
                }
            }
        }
    }
}

/**
 * A task's row in its card: swiped towards the end it is ticked, towards
 * the start it is put off to [TaskText.postponed]'s day, as the bell's
 * and Files' rows swipe; the same two are the row's own actions for a
 * screen reader.
 */
@Composable
fun SwipeTask(row: TaskRow, model: TasksModel, setting: RowSetting, shape: Shape, fresh: Boolean, modifier: Modifier = Modifier) {
    val done = row.done || row.id in model.ticked
    val open = !done && setting.writable
    val state = rememberSwipeToDismissBoxState()
    val now by rememberUpdatedState(row)
    val haptics = LocalHapticFeedback.current
    // Once per swipe that went past the threshold; the row settles back in
    // place, where it is seen ticked or leaves for its new day.
    LaunchedEffect(state.settledValue) {
        when (state.settledValue) {
            SwipeToDismissBoxValue.StartToEnd -> {
                haptics.performHapticFeedback(HapticFeedbackType.Confirm)
                state.snapTo(SwipeToDismissBoxValue.Settled)
                model.complete(now, true)
            }
            SwipeToDismissBoxValue.EndToStart -> {
                haptics.performHapticFeedback(HapticFeedbackType.Confirm)
                state.snapTo(SwipeToDismissBoxValue.Settled)
                model.postpone(now)
            }
            SwipeToDismissBoxValue.Settled -> Unit
        }
    }
    val putOff = TaskText.day(TaskText.postponed(row.due), setting.today, setting.words)
    val actions = if (open) listOf(CustomAccessibilityAction(putOff) { model.postpone(now); true }) else emptyList()
    SwipeToDismissBox(
        state,
        modifier = modifier.clip(shape).semantics { customActions = actions },
        enableDismissFromStartToEnd = open,
        enableDismissFromEndToStart = open,
        backgroundContent = {
            when (state.dismissDirection) {
                SwipeToDismissBoxValue.StartToEnd -> Uncovered(R.drawable.ic_check, stringResource(R.string.complete), hearthColours.ok, MaterialTheme.colorScheme.surface, start = true)
                SwipeToDismissBoxValue.EndToStart -> Uncovered(R.drawable.ic_task_postpone, putOff, MaterialTheme.colorScheme.primary, MaterialTheme.colorScheme.onPrimary, start = false)
                SwipeToDismissBoxValue.Settled -> Unit
            }
        },
    ) { TaskRowView(row, done, model, setting, fresh) }
}

/** What a swipe uncovers: the action's icon beside its word. */
@Composable
private fun Uncovered(icon: Int, label: String, colour: Color, on: Color, start: Boolean) {
    Row(
        Modifier.fillMaxSize().background(colour).padding(horizontal = 24.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp, if (start) Alignment.Start else Alignment.End),
    ) {
        Icon(painterResource(icon), null, tint = on)
        Text(label, style = MaterialTheme.typography.labelLarge, color = on)
    }
}

/**
 * A task's row: its [Tick], its title (struck through when done), and a
 * line that wraps with its list, due (red when late), repeat, subtasks,
 * notes and labels. A tap opens it. [fresh]: just added (its first
 * drawing ends the quick add's span).
 */
@Composable
private fun TaskRowView(row: TaskRow, done: Boolean, model: TasksModel, setting: RowSetting, fresh: Boolean) {
    val muted = MaterialTheme.colorScheme.onSurfaceVariant
    Row(
        Modifier.fillMaxWidth().heightIn(min = 60.dp)
            .background(if (row.id == model.open) MaterialTheme.colorScheme.primaryContainer else hearthColours.fill)
            .clickable { model.openTask(row.id) }
            .padding(start = 4.dp + LEVEL * row.depth.toInt(), end = Gutter)
            .then(if (fresh) Modifier.drawWithContent { drawContent(); QuickAddSpan.drawn() } else Modifier)
            .testTag("task:${row.summary}"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Tick(done, row.priority.toInt(), setting.writable, "check:${row.summary}") { model.complete(row, it) }
        Column(Modifier.weight(1f).padding(start = 4.dp, top = 10.dp, bottom = 10.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(
                row.summary,
                style = MaterialTheme.typography.bodyLarge,
                color = if (done) muted else MaterialTheme.colorScheme.onSurface,
                textDecoration = if (done) TextDecoration.LineThrough else null,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            Facts(row, done, setting, muted)
        }
    }
}

/** The row's second line; nothing at all when there is nothing to say. */
@Composable
private fun Facts(row: TaskRow, done: Boolean, setting: RowSetting, muted: Color) {
    val due = row.due?.let { TaskText.under(setting.head, it, setting.today, setting.words, h24 = setting.h24) }.orEmpty()
    val list = row.listName.takeIf { setting.showList }.orEmpty()
    if (due.isEmpty() && list.isEmpty() && !row.repeats && row.children == 0u && !row.hasNotes && row.labels.isEmpty()) return
    FlowRow(horizontalArrangement = Arrangement.spacedBy(12.dp), itemVerticalAlignment = Alignment.CenterVertically) {
        if (list.isNotEmpty()) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Box(Modifier.size(8.dp).background(listColour(row.listColor), CircleShape))
                Fact(list, muted)
            }
        }
        if (due.isNotEmpty()) Fact(due, if (row.due?.overdue == true && !done) MaterialTheme.colorScheme.error else muted, R.drawable.ic_task_due)
        if (row.repeats) FactIcon(R.drawable.ic_task_repeat, stringResource(R.string.repeat), muted)
        if (row.children > 0u) Fact("${row.children - row.openChildren}/${row.children}", muted, R.drawable.ic_task_subtasks)
        if (row.hasNotes) FactIcon(R.drawable.ic_task_notes, stringResource(R.string.task_notes), muted)
        for (l in row.labels) Fact(l, muted, R.drawable.ic_task_label)
    }
}

/** A few words of the second line, after their icon. */
@Composable
private fun Fact(text: String, colour: Color, icon: Int? = null) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        if (icon != null) Icon(painterResource(icon), null, Modifier.size(16.dp), tint = colour)
        Text(text, style = MaterialTheme.typography.bodyMedium, color = colour, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** A fact its icon says alone. */
@Composable
private fun FactIcon(icon: Int, words: String, colour: Color) {
    Icon(painterResource(icon), words, Modifier.size(16.dp), tint = colour)
}
