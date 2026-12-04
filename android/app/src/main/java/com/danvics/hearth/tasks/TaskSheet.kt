package com.danvics.hearth.tasks

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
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
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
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
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.core.TaskDetail
import com.danvics.hearth.core.TaskEditArg
import com.danvics.hearth.notes.ActionSheet
import com.danvics.hearth.notes.SheetRow
import com.danvics.hearth.ui.Gutter
import java.time.Instant
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZoneOffset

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

/**
 * The open task's sheet (Hearth's task panel): complete, the title and
 * notes (saved as the sheet closes), the due day and time, repeat,
 * priority, list and section, delete. Each choice is made on the device
 * at once and sent by the core. A task in a list it may not change is
 * shown, not edited.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TaskSheet(model: TasksModel) {
    val d = model.detail ?: return
    val row = d.row
    val ro = !d.writable
    // Not keyed by the id: a task made here changes its id once while
    // open (Hearth's), and what is being typed must stay.
    var summary by remember { mutableStateOf(row.summary) }
    var notes by remember { mutableStateOf(d.description) }
    var picker by remember { mutableStateOf<Picker?>(null) }
    // Deleted from this sheet: nothing typed is saved after.
    val deleted = remember { booleanArrayOf(false) }
    // Typed text is saved when the sheet goes, however it goes (a swipe,
    // Back, a tap outside).
    val latest by rememberUpdatedState(Triple(d, summary, notes))
    DisposableEffect(Unit) {
        onDispose {
            val (dd, s, n) = latest
            val newSummary = s.trim().takeIf { it.isNotEmpty() && it != dd.row.summary }
            val newNotes = n.takeIf { it != dd.description }
            if (!deleted[0] && dd.writable && (newSummary != null || newNotes != null)) model.update(dd.row.id, edit(summary = newSummary, description = newNotes))
        }
    }
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    ModalBottomSheet(onDismissRequest = { model.openTask(null) }, sheetState = sheet, containerColor = MaterialTheme.colorScheme.surfaceContainer) {
        Column(Modifier.navigationBarsPadding().imePadding().verticalScroll(rememberScrollState()).padding(bottom = 8.dp).testTag("task-sheet")) {
            val done = stringResource(R.string.complete)
            val undone = stringResource(R.string.not_done)
            Row(Modifier.fillMaxWidth().padding(end = Gutter), verticalAlignment = Alignment.CenterVertically) {
                IconButton(
                    onClick = { model.complete(row, !row.done) },
                    enabled = !ro,
                    modifier = Modifier.padding(start = 4.dp).testTag("sheet-check").semantics { contentDescription = if (row.done) undone else done },
                ) {
                    Icon(painterResource(if (row.done) R.drawable.ic_task_on else R.drawable.ic_task_off), null, Modifier.size(26.dp), tint = priorityColour(row.priority.toInt()))
                }
                Plain(summary, { summary = it.replace('\n', ' ') }, stringResource(R.string.title), ro, "sheet-title", MaterialTheme.typography.titleLarge, row.done)
            }
            Row(Modifier.fillMaxWidth().padding(start = 4.dp, end = Gutter), verticalAlignment = Alignment.Top) {
                Box(Modifier.size(48.dp), contentAlignment = Alignment.Center) {
                    Icon(painterResource(R.drawable.ic_task_notes), null, Modifier.size(20.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
                }
                Plain(notes, { notes = it }, stringResource(R.string.task_notes), ro, "sheet-notes", MaterialTheme.typography.bodyLarge, false, single = false)
            }
            HorizontalDivider(Modifier.padding(vertical = 4.dp), color = MaterialTheme.colorScheme.outlineVariant)
            DueRows(d, ro, onDate = { picker = Picker.Date }, onTime = { picker = Picker.Time }, onClear = { model.update(row.id, edit(due = "", rrule = "")) })
            if (d.dueText.isNotEmpty()) {
                Field(R.drawable.ic_task_repeat, stringResource(R.string.repeat), repeatName(d.rrule), ro, "sheet-repeat") { picker = Picker.Repeat }
            }
            PriorityRow(TaskText.level(d.priorityValue), ro) { level -> model.update(row.id, edit(priority = TaskText.priorityOf(level))) }
            Field(R.drawable.ic_task_list, stringResource(R.string.list), model.listName(row.list) ?: row.listName, ro, "sheet-list") { picker = Picker.List }
            if (d.sections.isNotEmpty()) {
                Field(R.drawable.ic_task_subtasks, stringResource(R.string.section), row.section.ifEmpty { stringResource(R.string.no_section) }, ro, "sheet-section") { picker = Picker.Section }
            }
            if (!ro) {
                HorizontalDivider(Modifier.padding(vertical = 4.dp), color = MaterialTheme.colorScheme.outlineVariant)
                SheetRow(R.drawable.ic_delete, stringResource(R.string.delete), "sheet-delete", MaterialTheme.colorScheme.error) { deleted[0] = true; model.delete(row.id) }
            }
        }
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

/** A text field with no box: the sheet's title and notes. */
@Composable
private fun androidx.compose.foundation.layout.RowScope.Plain(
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
        singleLine = single,
        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, imeAction = if (single) ImeAction.Done else ImeAction.Default),
        keyboardActions = KeyboardActions.Default,
        colors = TextFieldDefaults.colors(
            focusedContainerColor = Color.Transparent, unfocusedContainerColor = Color.Transparent, disabledContainerColor = Color.Transparent,
            focusedIndicatorColor = Color.Transparent, unfocusedIndicatorColor = Color.Transparent,
        ),
        modifier = Modifier.weight(1f).testTag(tag),
    )
}

/** The due's day (and its time when it has a day), and a way to clear it. */
@Composable
private fun DueRows(d: TaskDetail, ro: Boolean, onDate: () -> Unit, onTime: () -> Unit, onClear: () -> Unit) {
    val split = TaskText.split(d.dueText)
    val late = d.row.due?.overdue == true && !d.row.done
    Row(
        Modifier.fillMaxWidth().heightIn(min = 52.dp).clickable(enabled = !ro, onClick = onDate).padding(start = Gutter, end = 4.dp).testTag("sheet-due"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(painterResource(R.drawable.ic_task_due), null, Modifier.size(24.dp), tint = if (late) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.width(16.dp))
        Text(
            split?.let { TaskText.date(it.first) } ?: stringResource(R.string.due_date),
            style = MaterialTheme.typography.bodyLarge,
            color = when {
                split == null -> MaterialTheme.colorScheme.onSurfaceVariant
                late -> MaterialTheme.colorScheme.error
                else -> MaterialTheme.colorScheme.onSurface
            },
            modifier = Modifier.weight(1f),
        )
        if (split != null) {
            TextButton(onClick = onTime, enabled = !ro, modifier = Modifier.testTag("sheet-time")) {
                Text(split.second?.let { t -> TaskText.time(java.time.ZonedDateTime.of(split.first, t, java.time.ZoneId.systemDefault()).toInstant().toEpochMilli(), h24 = android.text.format.DateFormat.is24HourFormat(LocalContext.current)) } ?: stringResource(R.string.add_time))
            }
            if (!ro) {
                IconButton(onClick = onClear, modifier = Modifier.testTag("sheet-no-date")) {
                    Icon(painterResource(R.drawable.ic_close), stringResource(R.string.no_date), tint = MaterialTheme.colorScheme.onSurfaceVariant)
                }
            }
        }
    }
}

/** A field of the sheet: its icon, its name and its value. */
@Composable
private fun Field(icon: Int, label: String, value: String, ro: Boolean, tag: String, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 52.dp).clickable(enabled = !ro, onClick = onClick).padding(horizontal = Gutter).testTag(tag),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(painterResource(icon), null, Modifier.size(24.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.width(16.dp))
        Text(label, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f))
        Text(value, style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1)
    }
}

/** The four priorities as flags; the task's is filled. */
@Composable
private fun PriorityRow(level: Int, ro: Boolean, onPick: (Int) -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).padding(start = Gutter, end = 4.dp).testTag("sheet-priority"), verticalAlignment = Alignment.CenterVertically) {
        Icon(painterResource(R.drawable.ic_task_flag), null, Modifier.size(24.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.width(16.dp))
        Text(stringResource(R.string.priority), style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f))
        for (l in listOf(1, 2, 3, 0)) {
            val name = stringResource(R.string.priority_n, if (l == 0) 4 else l)
            IconButton(onClick = { onPick(l) }, enabled = !ro, modifier = Modifier.testTag("priority:$l").semantics { contentDescription = name }) {
                Icon(painterResource(if (l == level) R.drawable.ic_task_flag_on else R.drawable.ic_task_flag), null, tint = priorityColour(l))
            }
        }
    }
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
private fun repeatName(rule: String): String = when (rule) {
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
    val state = rememberTimePickerState(t.hour, t.minute, android.text.format.DateFormat.is24HourFormat(LocalContext.current))
    AlertDialog(
        onDismissRequest = onDismiss,
        confirmButton = { TextButton(onClick = { onPick(LocalTime.of(state.hour, state.minute)) }, modifier = Modifier.testTag("time-ok")) { Text(stringResource(R.string.done)) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(com.danvics.hearth.shared.R.string.cancel)) } },
        text = { TimePicker(state) },
    )
}
