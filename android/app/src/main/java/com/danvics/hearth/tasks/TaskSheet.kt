package com.danvics.hearth.tasks

import android.text.format.DateFormat
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DatePicker
import androidx.compose.material3.DatePickerDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.material3.TimePicker
import androidx.compose.material3.rememberDatePickerState
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.material3.rememberTimePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.core.TaskDetail
import com.danvics.hearth.core.TaskEditArg
import com.danvics.hearth.notes.ActionSheet
import com.danvics.hearth.notes.SheetRow
import com.danvics.hearth.ui.Gutter
import com.danvics.hearth.ui.tagsAsIds
import java.time.Instant
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZoneId
import java.time.ZoneOffset
import java.time.ZonedDateTime
import java.util.Locale

/** A task's sheet's pickers (one at a time). */
private enum class Picker { Date, Time, Repeat, List, Section }

/** An edit of one field (the rest kept). */
private fun edit(
    summary: String? = null,
    description: String? = null,
    due: String? = null,
    rrule: String? = null,
    priority: Long? = null,
    section: String? = null,
) = TaskEditArg(summary, description, due, rrule, priority, section, "")

/** The open task over the list (phones, and tablets without room for
 *  [TaskPane]). */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TaskSheet(model: TasksModel) {
    val d = model.detail ?: return
    ModalBottomSheet(
        onDismissRequest = { model.openTask(null) },
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = MaterialTheme.colorScheme.surfaceContainer,
    ) {
        Column(Modifier.tagsAsIds().navigationBarsPadding().imePadding().verticalScroll(rememberScrollState()).padding(bottom = 8.dp).testTag("task-sheet")) { TaskFields(model, d) }
    }
}

/** The open task beside the list (wide tablets). */
@Composable
fun TaskPane(model: TasksModel, modifier: Modifier) {
    val d = model.detail ?: return
    Column(modifier.statusBarsPadding().navigationBarsPadding().imePadding()) {
        Row(Modifier.fillMaxWidth().heightIn(min = 64.dp).padding(end = 4.dp), horizontalArrangement = Arrangement.End, verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = { model.openTask(null) }, modifier = Modifier.testTag("task-close")) { Icon(painterResource(R.drawable.ic_close), stringResource(R.string.close)) }
        }
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).testTag("task-sheet")) {
            // Another task opened: its own fields, the last one's typing
            // saved as they go.
            key(model.opens) { TaskFields(model, d) }
        }
    }
}

/**
 * A task's fields: its tick and title, its notes (both saved as the
 * fields go), then what is set by chips: the day (today, tomorrow, the
 * weekend, or picked), its time and repeat, the priority, the list and
 * section; then its labels, and Delete. Each choice is made on the device
 * at once and sent by the core. A task in a list it may not change is
 * shown, not edited.
 */
@Composable
private fun TaskFields(model: TasksModel, d: TaskDetail) {
    val row = d.row
    val ro = !d.writable
    // Not keyed by the id: a task made here changes its id once while
    // open (Hearth's), and what is being typed must stay.
    var summary by remember { mutableStateOf(row.summary) }
    var notes by remember { mutableStateOf(d.description) }
    var picker by remember { mutableStateOf<Picker?>(null) }
    // Deleted from here: nothing typed is saved after.
    val deleted = remember { booleanArrayOf(false) }
    // Typed text is saved when the fields go, however they go (a swipe,
    // Back, a tap outside, another task).
    val latest by rememberUpdatedState(Triple(d, summary, notes))
    DisposableEffect(Unit) {
        onDispose {
            val (dd, s, n) = latest
            val newSummary = s.trim().takeIf { it.isNotEmpty() && it != dd.row.summary }
            val newNotes = n.takeIf { it != dd.description }
            if (!deleted[0] && dd.writable && (newSummary != null || newNotes != null)) model.update(dd.row.id, edit(summary = newSummary, description = newNotes))
        }
    }
    Row(Modifier.fillMaxWidth().padding(start = 4.dp, end = 4.dp), verticalAlignment = Alignment.Top) {
        Box(Modifier.padding(top = 4.dp)) { Tick(row.done, row.priority.toInt(), !ro, "sheet-check", 28.dp) { model.complete(row, it) } }
        Column(Modifier.weight(1f)) {
            Plain(summary, { summary = it.replace('\n', ' ') }, stringResource(R.string.title), ro, "sheet-title", MaterialTheme.typography.titleLarge, row.done)
            Plain(notes, { notes = it }, stringResource(R.string.task_notes), ro, "sheet-notes", MaterialTheme.typography.bodyLarge, false, single = false)
        }
    }
    Spacer(Modifier.size(8.dp))
    DueChips(model, d, ro) { picker = it }
    val level = TaskText.level(d.priorityValue)
    Chips(R.drawable.ic_task_flag, stringResource(R.string.priority), "sheet-priority") {
        for (l in listOf(1, 2, 3, 0)) {
            // One without a priority says None, not a fourth flag.
            Chip(stringResource(priorityName(l)), l == level, ro, "priority:$l", if (l > 0) R.drawable.ic_task_flag_on else null, priorityColour(l)) {
                model.update(row.id, edit(priority = TaskText.priorityOf(l)))
            }
        }
    }
    Chips(R.drawable.ic_task_list, stringResource(R.string.list), "sheet-place") {
        val list = if (row.list == model.nav.inbox?.id) stringResource(R.string.inbox) else model.listName(row.list) ?: row.listName
        Chip(list, false, ro, "sheet-list", dot = listColour(row.listColor)) { picker = Picker.List }
        if (d.sections.isNotEmpty()) Chip(row.section.ifEmpty { stringResource(R.string.no_section) }, false, ro, "sheet-section", R.drawable.ic_task_subtasks) { picker = Picker.Section }
    }
    if (row.labels.isNotEmpty()) {
        Chips(R.drawable.ic_task_label, null, "sheet-labels") { for (l in row.labels) Text(l, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.padding(vertical = 12.dp)) }
    }
    if (!ro) {
        HorizontalDivider(Modifier.padding(top = 8.dp, bottom = 4.dp), color = MaterialTheme.colorScheme.outlineVariant)
        SheetRow(R.drawable.ic_delete, stringResource(R.string.delete), "sheet-delete", MaterialTheme.colorScheme.error) { deleted[0] = true; model.delete(row.id) }
    }
    when (picker) {
        Picker.Date -> DateDialog(d, onDismiss = { picker = null }) { day ->
            picker = null
            val time = TaskText.split(d.dueText)?.second
            model.update(row.id, edit(due = TaskText.dueOf(day, time)))
        }
        Picker.Time -> TimeDialog(d, onDismiss = { picker = null }) { time ->
            picker = null
            val day = TaskText.split(d.dueText)?.first ?: LocalDate.now()
            model.update(row.id, edit(due = TaskText.dueOf(day, time)))
        }
        Picker.Repeat -> ActionSheet("repeat-sheet", { picker = null }) {
            for (r in TaskText.repeats) {
                Choice(repeatName(r), r == d.rrule, "repeat:$r") { picker = null; model.update(row.id, edit(rrule = r)) }
            }
        }
        Picker.List -> ActionSheet("list-sheet", { picker = null }) {
            for (l in listOfNotNull(model.nav.inbox) + model.nav.lists.filter { it.writable }) {
                val name = if (l.id == model.nav.inbox?.id) stringResource(R.string.inbox) else l.name
                Choice(name, l.id == row.list, "move-to:${l.name}", dot = listColour(l.color)) { picker = null; if (l.id != row.list) model.move(row.id, l.id) }
            }
        }
        Picker.Section -> ActionSheet("section-sheet", { picker = null }) {
            Choice(stringResource(R.string.no_section), row.section.isEmpty(), "section-to:") { picker = null; model.update(row.id, edit(section = "")) }
            for (s in d.sections) Choice(s, s == row.section, "section-to:$s") { picker = null; model.update(row.id, edit(section = s)) }
        }
        null -> Unit
    }
}

/** A text field with no box: the title ([single]: one paragraph, however
 *  many lines it wraps to) and the notes. */
@Composable
private fun Plain(
    value: String,
    onChange: (String) -> Unit,
    placeholder: String,
    ro: Boolean,
    tag: String,
    style: androidx.compose.ui.text.TextStyle,
    struck: Boolean,
    single: Boolean = true,
) {
    TextField(
        value = value,
        onValueChange = onChange,
        readOnly = ro,
        placeholder = { Text(placeholder) },
        textStyle = style.copy(textDecoration = if (struck) TextDecoration.LineThrough else null),
        maxLines = if (single) 4 else Int.MAX_VALUE,
        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, imeAction = if (single) ImeAction.Done else ImeAction.Default),
        keyboardActions = KeyboardActions.Default,
        colors = TextFieldDefaults.colors(
            focusedContainerColor = Color.Transparent, unfocusedContainerColor = Color.Transparent, disabledContainerColor = Color.Transparent,
            focusedIndicatorColor = Color.Transparent, unfocusedIndicatorColor = Color.Transparent,
        ),
        modifier = Modifier.fillMaxWidth().testTag(tag),
    )
}

/**
 * The due: a chip for each day offered at a tap, the picked day's own
 * (which opens the calendar), and, once there is a day, its time, its
 * repeat and a way to clear it.
 */
@Composable
private fun DueChips(model: TasksModel, d: TaskDetail, ro: Boolean, onPick: (Picker) -> Unit) {
    val split = TaskText.split(d.dueText)
    val today = LocalDate.now()
    val days = TaskText.quickDays(today)
    val late = d.row.due?.overdue == true && !d.row.done
    val named = days.any { it.day == split?.first }
    val pattern = remember { DateFormat.getBestDateTimePattern(Locale.getDefault(), "EEEdMMM") }
    Chips(R.drawable.ic_task_due, stringResource(R.string.due_date), "sheet-dues", if (late) MaterialTheme.colorScheme.error else null) {
        for (q in days) {
            val name = when (q.name) {
                TaskText.QuickDay.Name.Today -> R.string.today
                TaskText.QuickDay.Name.Tomorrow -> R.string.tomorrow
                TaskText.QuickDay.Name.Weekend -> R.string.weekend
                TaskText.QuickDay.Name.NextWeek -> R.string.next_week
            }
            Chip(stringResource(name), q.day == split?.first, ro, "due:${q.name}") { model.update(d.row.id, edit(due = TaskText.dueOf(q.day, split?.second))) }
        }
        Chip(if (split != null && !named) TaskText.date(split.first, pattern) else stringResource(R.string.pick_date), split != null && !named, ro, "sheet-due") { onPick(Picker.Date) }
    }
    if (split == null) return
    Chips(R.drawable.ic_clock, null, "sheet-when") {
        val h24 = DateFormat.is24HourFormat(LocalContext.current)
        val time = split.second?.let { TaskText.time(ZonedDateTime.of(split.first, it, ZoneId.systemDefault()).toInstant().toEpochMilli(), h24 = h24) }
        Chip(time ?: stringResource(R.string.add_time), time != null, ro, "sheet-time") { onPick(Picker.Time) }
        Chip(if (d.rrule.isEmpty()) stringResource(R.string.repeat) else repeatName(d.rrule), d.rrule.isNotEmpty(), ro, "sheet-repeat", R.drawable.ic_task_repeat) { onPick(Picker.Repeat) }
        if (!ro) Chip(stringResource(R.string.no_date), false, false, "sheet-no-date", R.drawable.ic_close) { model.update(d.row.id, edit(due = "", rrule = "")) }
    }
}

/** One line of the fields: what it is by its icon ([says] to a screen
 *  reader), then its chips, wrapping. */
@Composable
private fun Chips(icon: Int, says: String?, tag: String, tint: Color? = null, chips: @Composable () -> Unit) {
    Row(Modifier.fillMaxWidth().padding(start = Gutter, end = Gutter, top = 4.dp).testTag(tag), verticalAlignment = Alignment.Top) {
        Box(Modifier.height(48.dp).width(24.dp), contentAlignment = Alignment.Center) {
            Icon(painterResource(icon), says, Modifier.size(22.dp), tint = tint ?: MaterialTheme.colorScheme.onSurfaceVariant)
        }
        Spacer(Modifier.width(12.dp))
        FlowRow(Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(8.dp)) { chips() }
    }
}

/** A choice as a chip: [on] is the task's own, in the accent. */
@Composable
private fun Chip(label: String, on: Boolean, ro: Boolean, tag: String, icon: Int? = null, tint: Color? = null, dot: Color? = null, onClick: () -> Unit) {
    FilterChip(
        selected = on,
        onClick = onClick,
        enabled = !ro,
        label = { Text(label, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        leadingIcon = when {
            dot != null -> ({ Box(Modifier.size(10.dp).background(dot, CircleShape)) })
            icon != null -> ({ Icon(painterResource(icon), null, Modifier.size(18.dp), tint = tint ?: LocalContentColor.current) })
            else -> null
        },
        shape = CircleShape,
        border = null,
        colors = FilterChipDefaults.filterChipColors(containerColor = MaterialTheme.colorScheme.surfaceContainerHighest),
        modifier = Modifier.testTag(tag),
    )
}

/** One choice of a picker sheet, marked when it is the task's. */
@Composable
private fun Choice(label: String, on: Boolean, tag: String, dot: Color? = null, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 52.dp).clickable(onClick = onClick).padding(horizontal = Gutter).testTag(tag),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (dot != null) {
            Box(Modifier.size(24.dp), contentAlignment = Alignment.Center) { Box(Modifier.size(12.dp).background(dot, CircleShape)) }
            Spacer(Modifier.width(16.dp))
        }
        Text(label, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f))
        if (on) Icon(painterResource(R.drawable.ic_check), null, Modifier.size(20.dp), tint = MaterialTheme.colorScheme.primary)
    }
}

/** A repeat rule's name, as the web names the ones it offers. */
@Composable
fun repeatName(rule: String): String = when (rule) {
    "" -> stringResource(R.string.repeat_never)
    "FREQ=DAILY" -> stringResource(R.string.every_day)
    "FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR" -> stringResource(R.string.every_weekday)
    "FREQ=WEEKLY" -> stringResource(R.string.every_week)
    "FREQ=MONTHLY" -> stringResource(R.string.every_month)
    "FREQ=YEARLY" -> stringResource(R.string.every_year)
    else -> stringResource(R.string.repeat_custom)
}

/** Material's date picker on the task's day (today when it has none). */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun DateDialog(d: TaskDetail, onDismiss: () -> Unit, onPick: (LocalDate) -> Unit) {
    val day = TaskText.split(d.dueText)?.first ?: LocalDate.now()
    // The picker counts in UTC midnights.
    val state = rememberDatePickerState(initialSelectedDateMillis = day.atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli())
    DatePickerDialog(
        onDismissRequest = onDismiss,
        confirmButton = {
            TextButton(onClick = {
                state.selectedDateMillis?.let { onPick(Instant.ofEpochMilli(it).atZone(ZoneOffset.UTC).toLocalDate()) } ?: onDismiss()
            }, modifier = Modifier.testTag("date-ok")) { Text(stringResource(R.string.done)) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(com.danvics.hearth.shared.R.string.cancel)) } },
    ) { DatePicker(state) }
}

/** Material's time picker on the task's time (9:00 when it has none). */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun TimeDialog(d: TaskDetail, onDismiss: () -> Unit, onPick: (LocalTime) -> Unit) {
    val t = TaskText.split(d.dueText)?.second ?: LocalTime.of(9, 0)
    val state = rememberTimePickerState(t.hour, t.minute, DateFormat.is24HourFormat(LocalContext.current))
    AlertDialog(
        onDismissRequest = onDismiss,
        confirmButton = { TextButton(onClick = { onPick(LocalTime.of(state.hour, state.minute)) }, modifier = Modifier.testTag("time-ok")) { Text(stringResource(R.string.done)) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(com.danvics.hearth.shared.R.string.cancel)) } },
        text = { TimePicker(state) },
    )
}
