package com.danvics.hearth.tasks

import android.text.format.DateFormat
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.OffsetMapping
import androidx.compose.ui.text.input.TransformedText
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.core.QuickReading
import com.danvics.hearth.core.TaskViewArg
import com.danvics.hearth.ui.hearthColours
import java.time.LocalDate

/**
 * Quick add, Todoist's: one line ("Pay rent tomorrow 9am #Home p1"), the
 * words Hearth read highlighted as typed and what they set shown under
 * it; Enter (or send) adds the task to the view at once and keeps the
 * keyboard for the next. [into] names the list it goes to when a list is
 * shown. [quickAsked] growing puts the caret in it.
 */
@Composable
fun QuickAdd(model: TasksModel, into: String?, quickAsked: Int, today: LocalDate, words: TaskText.Words, onAdded: (String) -> Unit) {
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
                placeholder = { Text(if (into != null) stringResource(R.string.add_to_list, into) else stringResource(R.string.add_task), maxLines = 1, overflow = TextOverflow.Ellipsis) },
                leadingIcon = { Icon(painterResource(R.drawable.ic_add), null, tint = MaterialTheme.colorScheme.primary) },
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
    FlowRow(
        Modifier.fillMaxWidth().padding(start = 4.dp, bottom = 8.dp).testTag("quick-reading"),
        horizontalArrangement = Arrangement.spacedBy(6.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        r.due?.let { Pill(R.drawable.ic_task_due, TaskText.due(it, today, words, h24 = h24), MaterialTheme.colorScheme.primary) }
        if (r.rrule.isNotEmpty()) Pill(R.drawable.ic_task_repeat, repeatName(r.rrule), MaterialTheme.colorScheme.primary)
        val here = (model.view as? TaskViewArg.List)?.id
        if (r.list != here && r.list != 0L) model.listName(r.list)?.let { Pill(R.drawable.ic_task_list, if (r.section.isEmpty()) it else "$it / ${r.section}", muted) }
        else if (r.section.isNotEmpty()) Pill(R.drawable.ic_task_list, r.section, muted)
        r.priority?.let { p ->
            val level = TaskText.level(p)
            if (level > 0) Pill(R.drawable.ic_task_flag_on, stringResource(priorityName(level)), priorityColour(level))
        }
        for (l in r.labels) Pill(R.drawable.ic_task_label, l, muted)
    }
}

/** One thing Hearth read: its icon in [colour] and its words. */
@Composable
private fun Pill(icon: Int, text: String, colour: Color) {
    Row(
        Modifier.background(hearthColours.fill, RoundedCornerShape(8.dp)).padding(horizontal = 10.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Icon(painterResource(icon), null, Modifier.size(16.dp), tint = colour)
        Text(text, style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurface)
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
