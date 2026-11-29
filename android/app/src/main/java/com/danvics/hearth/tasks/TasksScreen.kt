package com.danvics.hearth.tasks

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Checkbox
import androidx.compose.material3.DatePicker
import androidx.compose.material3.DatePickerDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberDatePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.core.TaskInfo
import com.danvics.hearth.ui.EmptyState
import com.danvics.hearth.ui.HearthTopBar
import com.danvics.hearth.ui.SectionTitle
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle

/**
 * Tasks, the app's own list: the lists as chips (All first), open tasks
 * with a box to tick, the done ones under Completed, New task and a
 * task's sheet (title, due date, notes, Save, Delete). [onBack] is null
 * where it is a place of its own.
 */
@Composable
fun TasksScreen(model: TasksModel, onBack: (() -> Unit)?) {
    if (onBack != null) BackHandler(onBack = onBack)
    val s by model.tasks.collectAsState()
    var editing by remember { mutableStateOf<TaskInfo?>(null) }
    var creating by rememberSaveable { mutableStateOf(false) }
    Scaffold(
        topBar = {
            HearthTopBar(stringResource(R.string.tasks), onBack = onBack) {
                IconButton(onClick = { creating = true }, modifier = Modifier.testTag("task-new")) {
                    Icon(painterResource(R.drawable.ic_add), stringResource(R.string.new_task))
                }
            }
        },
        containerColor = MaterialTheme.colorScheme.background,
    ) { padding ->
        Box(Modifier.padding(padding).fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            Column(Modifier.widthIn(max = 840.dp).fillMaxSize()) {
                if (s.busy) LinearProgressIndicator(Modifier.fillMaxWidth()) else Box(Modifier.padding(top = 4.dp))
                Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 12.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    FilterChip(selected = s.list == null, onClick = { model.show(null) }, label = { Text(stringResource(R.string.all)) }, modifier = Modifier.testTag("task-list-all"))
                    for (l in s.lists) {
                        FilterChip(selected = s.list == l.id, onClick = { model.show(l.id) }, label = { Text(l.name) }, modifier = Modifier.testTag("task-list-${l.id}"))
                    }
                }
                when {
                    s.stale -> Text(stringResource(R.string.changed_elsewhere), color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(16.dp).testTag("task-stale"))
                    s.problem != null -> Text(s.problem!!.ifEmpty { stringResource(R.string.error_offline) }, color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(16.dp))
                }
                val open = s.tasks.filter { !it.done }
                val done = s.tasks.filter { it.done }
                if (s.known && s.tasks.isEmpty()) {
                    EmptyState(R.drawable.ic_app_tasks, stringResource(R.string.no_tasks))
                } else {
                    LazyColumn(Modifier.fillMaxSize().testTag("tasks")) {
                        items(open, key = { "${it.list}/${it.uri}" }) { t -> TaskRow(t, model, onOpen = { editing = t }) }
                        if (done.isNotEmpty()) {
                            item { SectionTitle(stringResource(R.string.completed)) }
                            items(done, key = { "${it.list}/${it.uri}" }) { t -> TaskRow(t, model, onOpen = { editing = t }) }
                        }
                    }
                }
            }
        }
    }
    if (creating) TaskDialog(null, onDismiss = { creating = false }) { title, _, due ->
        creating = false
        if (title.isNotBlank()) model.create(title, due)
    }
    editing?.let { t ->
        TaskDialog(t, onDismiss = { editing = null }, onDelete = { editing = null; model.delete(t) }) { title, notes, due ->
            editing = null
            model.save(t, title, notes, due)
        }
    }
}

@Composable
private fun TaskRow(t: TaskInfo, model: TasksModel, onOpen: () -> Unit) {
    ListItem(
        leadingContent = { Checkbox(checked = t.done, onCheckedChange = { model.setDone(t, it) }, modifier = Modifier.testTag("task-done:${t.summary}")) },
        headlineContent = {
            Text(t.summary, textDecoration = if (t.done) TextDecoration.LineThrough else null, color = if (t.done) MaterialTheme.colorScheme.onSurfaceVariant else MaterialTheme.colorScheme.onSurface)
        },
        supportingContent = if (t.due.isNotEmpty()) ({ Text(shownDate(t.due), color = MaterialTheme.colorScheme.onSurfaceVariant) }) else null,
        modifier = Modifier.clickable(onClick = onOpen).padding(start = if (t.parent.isNotEmpty()) 24.dp else 0.dp).testTag("task:${t.summary}"),
    )
}

/** A task's sheet; [task] null: a new one (no notes, no delete). */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun TaskDialog(task: TaskInfo?, onDismiss: () -> Unit, onDelete: (() -> Unit)? = null, onSave: (String, String, String) -> Unit) {
    var title by rememberSaveable { mutableStateOf(task?.summary.orEmpty()) }
    var notes by rememberSaveable { mutableStateOf(task?.description.orEmpty()) }
    var due by rememberSaveable { mutableStateOf(task?.due?.take(10).orEmpty()) }
    var picking by remember { mutableStateOf(false) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(if (task == null) R.string.new_task else R.string.tasks)) },
        text = {
            Column(Modifier.imePadding(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(title, { title = it }, label = { Text(stringResource(R.string.title)) }, singleLine = true, modifier = Modifier.fillMaxWidth().testTag("task-title"))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(if (due.isEmpty()) stringResource(R.string.no_due) else shownDate(due), Modifier.weight(1f))
                    TextButton(onClick = { picking = true }, modifier = Modifier.testTag("task-due")) { Text(stringResource(R.string.due)) }
                    if (due.isNotEmpty()) IconButton(onClick = { due = "" }) { Icon(painterResource(R.drawable.ic_close), stringResource(R.string.no_due)) }
                }
                if (task != null) OutlinedTextField(notes, { notes = it }, label = { Text(stringResource(R.string.notes)) }, minLines = 2, modifier = Modifier.fillMaxWidth().testTag("task-notes"))
            }
        },
        confirmButton = { TextButton(onClick = { onSave(title, notes, due) }, enabled = title.isNotBlank(), modifier = Modifier.testTag("task-save")) { Text(stringResource(R.string.save)) } },
        dismissButton = {
            Row {
                if (onDelete != null) TextButton(onClick = onDelete, modifier = Modifier.testTag("task-delete")) { Text(stringResource(R.string.delete), color = MaterialTheme.colorScheme.error) }
                TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) }
            }
        },
    )
    if (picking) {
        val picker = rememberDatePickerState(initialSelectedDateMillis = due.takeIf { it.length == 10 }?.let { LocalDate.parse(it).atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli() })
        DatePickerDialog(
            onDismissRequest = { picking = false },
            confirmButton = {
                TextButton(onClick = {
                    picker.selectedDateMillis?.let { due = Instant.ofEpochMilli(it).atZone(ZoneOffset.UTC).toLocalDate().toString() }
                    picking = false
                }) { Text(stringResource(R.string.done)) }
            },
        ) { DatePicker(picker) }
    }
}

/** A due date as the device shows dates (`30 Nov 2026`); a time keeps its date part. */
private fun shownDate(d: String): String =
    runCatching { LocalDate.parse(d.take(10)).format(DateTimeFormatter.ofLocalizedDate(FormatStyle.MEDIUM)) }.getOrDefault(d)
