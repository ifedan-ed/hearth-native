package com.danvics.hearth.talk.chat

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DatePicker
import androidx.compose.material3.DatePickerDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.SelectableDates
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TimePicker
import androidx.compose.material3.rememberDatePickerState
import androidx.compose.material3.rememberTimePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.model.Later
import com.danvics.hearth.talk.model.TalkEvent
import com.danvics.hearth.talk.model.TalkService
import com.danvics.hearth.talk.model.said
import com.danvics.hearth.talk.ui.talkColours
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import java.time.DayOfWeek
import java.time.Instant
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZoneId
import java.time.ZoneOffset
import java.time.ZonedDateTime
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.time.format.TextStyle

/*
 * Send later (the web's later-ui.tsx): a long press on Send offers a few
 * times worked out in the person's time zone (Hearth's Settings, as the
 * web's; the device's when none is set), a custom time, and the
 * chat's scheduled messages; the list changes, sends at once or deletes
 * one. The core seals the words when they are written; Hearth sends them.
 */

/** One of the send menu's times. */
sealed interface Preset {
    val atMs: Long

    /** Today at 18:00 (offered before 17:00). */
    data class Today(override val atMs: Long) : Preset

    /** Tomorrow at 9:00. */
    data class Tomorrow(override val atMs: Long) : Preset

    /** Next Monday at 9:00 (unless that is tomorrow). */
    data class Monday(override val atMs: Long) : Preset
}

/** The send menu's times from [nowMs] in [zone], as the web's presets. */
fun presets(nowMs: Long, zone: ZoneId): List<Preset> {
    val now = Instant.ofEpochMilli(nowMs).atZone(zone)
    val today = now.toLocalDate()
    fun at(day: LocalDate, h: Int) = day.atTime(h, 0).atZone(zone).toInstant().toEpochMilli()
    val out = mutableListOf<Preset>()
    if (now.hour < 17) out += Preset.Today(at(today, 18))
    out += Preset.Tomorrow(at(today.plusDays(1), 9))
    val toMonday = (DayOfWeek.MONDAY.value - today.dayOfWeek.value + 7) % 7
    val days = if (toMonday == 0) 7 else toMonday
    if (days != 1) out += Preset.Monday(at(today.plusDays(days.toLong()), 9))
    return out
}

private val clock: DateTimeFormatter = DateTimeFormatter.ofLocalizedTime(FormatStyle.SHORT)

/** When a message goes, as the list and the notice say it. */
fun laterWhen(atMs: Long, zone: ZoneId): String =
    DateTimeFormatter.ofLocalizedDateTime(FormatStyle.MEDIUM, FormatStyle.SHORT).format(Instant.ofEpochMilli(atMs).atZone(zone))

/** The send menu (a sheet's content): the times, Custom time, and the
 *  scheduled messages when the chat has any. */
@Composable
fun SendLaterMenu(zone: ZoneId, scheduled: Int, onPick: (Long) -> Unit, onCustom: () -> Unit, onList: () -> Unit) {
    val c = talkColours
    val locale = LocalConfiguration.current.locales[0]
    val now = remember { System.currentTimeMillis() }
    Column(Modifier.fillMaxWidth().padding(bottom = 16.dp).testTag("later-menu")) {
        Text(stringResource(R.string.send_later), style = MaterialTheme.typography.titleMedium, color = c.text,
            modifier = Modifier.padding(horizontal = 20.dp, vertical = 8.dp))
        for (p in presets(now, zone)) {
            val time = clock.withLocale(locale).format(Instant.ofEpochMilli(p.atMs).atZone(zone))
            val label = when (p) {
                is Preset.Today -> stringResource(R.string.later_today, time)
                is Preset.Tomorrow -> stringResource(R.string.later_tomorrow, time)
                is Preset.Monday -> stringResource(R.string.later_weekday,
                    DayOfWeek.MONDAY.getDisplayName(TextStyle.FULL, locale), time)
            }
            MenuRow(R.drawable.ic_clock, label, "later-preset") { onPick(p.atMs) }
        }
        MenuRow(R.drawable.ic_calendar, stringResource(R.string.custom_time), "later-custom", onCustom)
        if (scheduled > 0) MenuRow(R.drawable.ic_clock, stringResource(R.string.scheduled_messages_n, scheduled), "later-list", onList)
    }
}

@Composable
private fun MenuRow(icon: Int, label: String, tag: String, onClick: () -> Unit) {
    val c = talkColours
    Row(
        Modifier.fillMaxWidth().heightIn(min = 52.dp).clickable(onClick = onClick).padding(horizontal = 20.dp).testTag(tag),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Icon(painterResource(icon), null, tint = c.muted)
        Text(label, color = c.text, style = MaterialTheme.typography.bodyLarge)
    }
}

/**
 * A day, then a time, in [zone] (the person's); only a time to come is
 * taken ([onPick] with Unix ms). [initialMs]: what it starts at (tomorrow
 * at 9:00 when null).
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LaterTimeDialog(zone: ZoneId, initialMs: Long?, onPick: (Long) -> Unit, onDismiss: () -> Unit) {
    val start = remember {
        Instant.ofEpochMilli(initialMs ?: presets(System.currentTimeMillis(), zone).first { it is Preset.Tomorrow }.atMs).atZone(zone)
    }
    var day by remember { mutableStateOf<LocalDate?>(null) }
    val today = remember { LocalDate.now(zone) }
    val picked = day
    if (picked == null) {
        // The date picker counts in UTC midnights.
        val dates = rememberDatePickerState(
            initialSelectedDateMillis = start.toLocalDate().atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli(),
            selectableDates = object : SelectableDates {
                override fun isSelectableDate(utcTimeMillis: Long) =
                    !Instant.ofEpochMilli(utcTimeMillis).atZone(ZoneOffset.UTC).toLocalDate().isBefore(today)
            },
        )
        DatePickerDialog(
            onDismissRequest = onDismiss,
            confirmButton = {
                TextButton(onClick = {
                    dates.selectedDateMillis?.let { day = Instant.ofEpochMilli(it).atZone(ZoneOffset.UTC).toLocalDate() }
                }, modifier = Modifier.testTag("later-date-ok")) { Text(stringResource(R.string.next)) }
            },
            dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) } },
        ) { DatePicker(dates) }
    } else {
        val time = rememberTimePickerState(start.hour, start.minute)
        var error by remember { mutableStateOf(false) }
        AlertDialog(
            onDismissRequest = onDismiss,
            title = { Text(stringResource(R.string.send_later)) },
            text = {
                Column {
                    // The zone's name, when it is not the device's.
                    if (zone != ZoneId.systemDefault()) {
                        Text(zone.id.replace('_', ' '), style = MaterialTheme.typography.labelMedium, modifier = Modifier.padding(bottom = 8.dp))
                    }
                    TimePicker(time)
                    if (error) Text(stringResource(R.string.later_choose_coming), color = MaterialTheme.colorScheme.error)
                }
            },
            confirmButton = {
                TextButton(onClick = {
                    val at = ZonedDateTime.of(picked, LocalTime.of(time.hour, time.minute), zone).toInstant().toEpochMilli()
                    if (at > System.currentTimeMillis()) onPick(at) else error = true
                }, modifier = Modifier.testTag("later-time-ok")) { Text(stringResource(R.string.schedule)) }
            },
            dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) } },
        )
    }
}

/** The list's state: the messages (null while loading) and the last
 *  refusal. */
data class LaterUi(val items: List<Later>? = null, val error: String? = null)

/** A chat's scheduled messages: listed from Hearth (opened by the core),
 *  read again when the chat's counts change. */
class LaterModel(private val talk: TalkService, val roomId: Long) : ViewModel() {
    private val state = MutableStateFlow(LaterUi())
    val ui: StateFlow<LaterUi> = state.asStateFlow()

    init {
        load()
        viewModelScope.launch {
            talk.events.collect { e -> if (e is TalkEvent.RoomChanged && e.roomId == roomId) load() }
        }
    }

    fun load() {
        viewModelScope.launch { attempt { state.update { it.copy(items = talk.scheduled(roomId)) } } }
    }

    fun sendNow(id: Long) = act { talk.sendLaterNow(roomId, id) }
    fun delete(id: Long) = act { talk.deleteLater(roomId, id) }
    fun edit(id: Long, text: String?, atMs: Long?) = act { talk.editLater(roomId, id, text, atMs) }

    private fun act(work: suspend () -> Unit) {
        viewModelScope.launch {
            attempt { work(); state.update { it.copy(items = talk.scheduled(roomId), error = null) } }
        }
    }

    private suspend fun attempt(work: suspend () -> Unit) {
        runCatching { work() }.onFailure { e -> state.update { it.copy(error = e.said(), items = it.items ?: emptyList()) } }
    }
}

/** The chat's scheduled messages (a sheet's content): each one's words and
 *  time, with Send now, Edit and Delete. */
@Composable
fun ScheduledList(model: LaterModel, zone: ZoneId) {
    val ui by model.ui.collectAsState()
    val c = talkColours
    var editing by remember { mutableStateOf<Later?>(null) }
    Column(Modifier.fillMaxWidth().padding(bottom = 16.dp).testTag("later-list-sheet")) {
        Text(stringResource(R.string.scheduled_messages), style = MaterialTheme.typography.titleMedium, color = c.text,
            modifier = Modifier.padding(horizontal = 20.dp, vertical = 8.dp))
        ui.error?.let { Text(it.ifEmpty { stringResource(com.danvics.hearth.shared.R.string.error_offline) }, color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(horizontal = 20.dp)) }
        val items = ui.items
        when {
            items == null -> {}
            items.isEmpty() -> Text(stringResource(R.string.no_scheduled), color = c.muted, modifier = Modifier.padding(20.dp))
            else -> LazyColumn {
                items(items, key = { it.id }) { l ->
                    Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 8.dp).testTag("later:${l.text}")) {
                        Text(l.text, color = c.text, maxLines = 3, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodyLarge)
                        Text(laterWhen(l.atMs, zone), color = c.muted, style = MaterialTheme.typography.bodyMedium)
                        Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                            TextButton(onClick = { model.sendNow(l.id) }, modifier = Modifier.testTag("later-now")) { Text(stringResource(R.string.send_now)) }
                            TextButton(onClick = { editing = l }, modifier = Modifier.testTag("later-edit")) { Text(stringResource(R.string.edit)) }
                            TextButton(onClick = { model.delete(l.id) }, modifier = Modifier.testTag("later-delete")) {
                                Text(stringResource(R.string.delete), color = MaterialTheme.colorScheme.error)
                            }
                        }
                    }
                }
            }
        }
    }
    editing?.let { l -> EditLater(l, zone, onSave = { text, at -> model.edit(l.id, text, at); editing = null }, onDismiss = { editing = null }) }
}

/** Changing one: its words, and its time by Change time. */
@Composable
private fun EditLater(l: Later, zone: ZoneId, onSave: (String?, Long?) -> Unit, onDismiss: () -> Unit) {
    var text by remember { mutableStateOf(l.text) }
    var at by remember { mutableStateOf(l.atMs) }
    var picking by remember { mutableStateOf(false) }
    LaunchedEffect(l.id) { text = l.text; at = l.atMs }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.edit)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(text, { text = it }, modifier = Modifier.fillMaxWidth().testTag("later-text"))
                Text(laterWhen(at, zone), modifier = Modifier.testTag("later-when"))
                TextButton(onClick = { picking = true }, modifier = Modifier.testTag("later-change-time")) { Text(stringResource(R.string.change_time)) }
            }
        },
        confirmButton = {
            TextButton(
                onClick = { onSave(text.trim().takeIf { it != l.text && it.isNotEmpty() }, at.takeIf { it != l.atMs }) },
                enabled = text.isNotBlank(), modifier = Modifier.testTag("later-save"),
            ) { Text(stringResource(R.string.save)) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) } },
    )
    if (picking) LaterTimeDialog(zone, at, onPick = { at = it; picking = false }, onDismiss = { picking = false })
}
