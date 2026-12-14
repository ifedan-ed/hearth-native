@file:OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class, androidx.compose.material3.ExperimentalMaterial3Api::class)

package com.danvics.hearth.copilot

import android.content.ClipData
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.AssistChip
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.ClipEntry
import androidx.compose.ui.platform.LocalClipboard
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.app.Timings
import com.danvics.hearth.core.CopilotAttachment
import com.danvics.hearth.core.CopilotPart
import com.danvics.hearth.core.CopilotPosition
import com.danvics.hearth.core.CopilotSource
import com.danvics.hearth.core.CopilotSteps
import com.danvics.hearth.core.CopilotSummaryRow
import com.danvics.hearth.core.CopilotTurn
import com.danvics.hearth.ui.hearthColours
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import com.danvics.hearth.shared.R as SharedR

/**
 * One turn of a chat as the web draws it (Thread.tsx): the question with
 * its files, Copy question, Edit (in place) and the arrows between its
 * versions; the answer's parts as Show steps says, a note when it was
 * stopped or failed, Continue, and the answer's tools: the arrows between
 * its answers, Copy answer (with its sources), Read aloud, Save as,
 * Answer again, Answer with another model, Branch from here, Summary and
 * the model that answered.
 */
@Composable
internal fun TurnView(model: CopilotModel, aloud: CopilotAloud, t: CopilotTurn, isLast: Boolean, onLink: (String) -> Unit) {
    val steps = model.prefs.steps
    // The turn being written: a stream's update ends its span as its frame
    // is drawn (the item's own layer; the list's draw does not run again).
    val drawn = if (isLast) Modifier.drawWithContent { drawContent(); Timings.end(CopilotModel.DRAWN_SPAN) } else Modifier
    // A citation tapped: its source in a small sheet, with Open.
    var source by remember { mutableStateOf<CopilotSource?>(null) }
    source?.let { s -> SourceSheet(s, onOpen = { source = null; if (s.link.isNotEmpty()) onLink(s.link) }, onDismiss = { source = null }) }
    val marked = model.branching == t.key
    val frame = if (marked) {
        Modifier.background(MaterialTheme.colorScheme.primary.copy(alpha = 0.08f), RoundedCornerShape(16.dp)).padding(8.dp)
    } else {
        Modifier
    }
    Column(Modifier.fillMaxWidth().then(drawn).then(frame).testTag("copilot-turn"), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        if (model.editing == t.key) {
            EditQuestion(t.question, onCancel = { model.editing = null }) { model.edit(t.key, it) }
        } else {
            Question(model, t)
        }
        val actions = MdActions(
            onCite = { n -> source = sourceOf(t, n) },
            onLink = onLink,
        )
        t.parts.forEach { p ->
            when (p) {
                is CopilotPart.Activity -> if (steps == CopilotSteps.LISTED) ListedSteps(p, t.live) { model.summary = t.key }
                is CopilotPart.Answer -> {
                    MdBlocks(p.blocks, actions, Modifier.testTag("copilot-answer"))
                    if (p.cited.isNotEmpty()) Sources(p.cited) { source = it }
                }
                is CopilotPart.Card -> ResultCard(p.card, model, onLink)
                is CopilotPart.Proposal -> ProposalCard(p.proposal, enabled = !model.writing, onLink) { yes -> model.decide(t.key, p.proposal.id, yes) }
            }
        }
        // While it works: the one live line (Summary), or the dots alone,
        // at the turn's foot as the web draws it (coming and going above
        // the answer, a step between its words, it moved the words a
        // person was reading).
        val working = t.working
        if (t.live && working != null) {
            when (steps) {
                CopilotSteps.HIDDEN -> if (t.parts.none { it is CopilotPart.Answer }) Dots()
                CopilotSteps.SUMMARY -> WorkingLine(working) { model.summary = t.key }
                CopilotSteps.LISTED -> Unit
            }
        }
        if (t.error.isNotEmpty()) {
            Text(t.error, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("copilot-error"))
        }
        if (!t.live) {
            if (t.stopped) {
                Text(stringResource(R.string.copilot_stopped), color = MaterialTheme.colorScheme.onSurfaceVariant,
                    style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("copilot-stopped"))
            } else if (t.failed.isNotEmpty()) {
                Text(t.failed, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium)
            }
            if (t.unfinished && isLast && !model.writing) {
                OutlinedButton(onClick = { model.goOn(t.key) }, modifier = Modifier.testTag("copilot-go-on")) { Text(stringResource(R.string.copilot_go_on)) }
            }
            AnswerTools(model, aloud, t, isLast, steps)
        }
    }
}

/** The question, on the trailing side: its files, its words, its tools. */
@Composable
private fun Question(model: CopilotModel, t: CopilotTurn) {
    val clipboard = LocalClipboard.current
    val scope = rememberCoroutineScope()
    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.End) {
        if (t.attachments.isNotEmpty()) {
            FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp),
                modifier = Modifier.padding(bottom = 6.dp).testTag("copilot-attached")) {
                t.attachments.forEach { a -> Attached(model, a) }
            }
        }
        Surface(shape = RoundedCornerShape(20.dp), color = hearthColours.fill, modifier = Modifier.widthIn(max = 560.dp)) {
            // Selectable in place, as the answer is.
            SelectionContainer {
                Text(t.question, Modifier.padding(horizontal = 16.dp, vertical = 10.dp), style = MaterialTheme.typography.bodyLarge)
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            t.versions?.let { v ->
                Arrows(v, R.string.copilot_version_previous, R.string.copilot_version_next, "copilot-version") { model.show(message = it) }
            }
            IconButton(onClick = { scope.launch { clipboard.setClipEntry(ClipEntry(ClipData.newPlainText("", t.question))) } },
                modifier = Modifier.testTag("copilot-copy-question")) {
                Icon(painterResource(R.drawable.ic_copy), stringResource(R.string.copilot_copy_question), Modifier.size(18.dp))
            }
            if (!t.live && !model.writing && t.key > 0) {
                IconButton(onClick = { model.editing = t.key }, modifier = Modifier.testTag("copilot-edit")) {
                    Icon(painterResource(R.drawable.ic_edit), stringResource(R.string.copilot_edit), Modifier.size(18.dp))
                }
            }
        }
    }
}

/** A question's file: a picture's preview, or a document's name. */
@Composable
private fun Attached(model: CopilotModel, a: CopilotAttachment) {
    if (a.kind != "picture") {
        AssistChip(onClick = {}, label = { Text(a.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
            leadingIcon = { Icon(painterResource(R.drawable.ic_file), null, Modifier.size(16.dp)) })
        return
    }
    var bitmap by remember { mutableStateOf<android.graphics.Bitmap?>(null) }
    LaunchedEffect(a.id) {
        val p = model.preview(a.id) ?: return@LaunchedEffect
        bitmap = withContext(Dispatchers.IO) { android.graphics.BitmapFactory.decodeFile(p) }
    }
    Box(Modifier.size(88.dp).clip(RoundedCornerShape(12.dp)).background(hearthColours.fill).semantics { contentDescription = a.name }) {
        bitmap?.let { androidx.compose.foundation.Image(it.asImageBitmap(), null, contentScale = ContentScale.Crop, modifier = Modifier.size(88.dp)) }
    }
}

/** "‹ 2 / 3 ›": moves between a question's versions or an answer's. */
@Composable
private fun Arrows(p: CopilotPosition, previous: Int, next: Int, tag: String, go: (Long) -> Unit) {
    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.testTag(tag)) {
        IconButton(onClick = { go(p.prev) }, enabled = p.prev != 0L, modifier = Modifier.testTag("$tag-previous")) {
            Icon(painterResource(R.drawable.ic_chevron_left), stringResource(previous), Modifier.size(18.dp))
        }
        Text(stringResource(R.string.copilot_position, p.at.toInt(), p.of.toInt()), style = MaterialTheme.typography.labelMedium)
        IconButton(onClick = { go(p.next) }, enabled = p.next != 0L, modifier = Modifier.testTag("$tag-next")) {
            Icon(painterResource(R.drawable.ic_chevron_right), stringResource(next), Modifier.size(18.dp))
        }
    }
}

/** The question edited in place: its words, Cancel and Send. */
@Composable
private fun EditQuestion(question: String, onCancel: () -> Unit, onSend: (String) -> Unit) {
    var text by remember { mutableStateOf(question) }
    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.End) {
        OutlinedTextField(text, { text = it }, label = { Text(stringResource(R.string.copilot_question)) }, maxLines = 8,
            modifier = Modifier.fillMaxWidth().testTag("copilot-edit-field"))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.padding(top = 8.dp)) {
            TextButton(onClick = onCancel, modifier = Modifier.testTag("copilot-edit-cancel")) { Text(stringResource(SharedR.string.cancel)) }
            Button(onClick = { onSend(text) }, enabled = text.isNotBlank(), modifier = Modifier.testTag("copilot-edit-send")) {
                Text(stringResource(R.string.copilot_send))
            }
        }
    }
}

/** The answer's tools, once it is done. */
@Composable
private fun AnswerTools(model: CopilotModel, aloud: CopilotAloud, t: CopilotTurn, isLast: Boolean, steps: CopilotSteps) {
    val clipboard = LocalClipboard.current
    val scope = rememberCoroutineScope()
    val answers = t.parts.filterIsInstance<CopilotPart.Answer>()
    val text = answers.joinToString("\n\n") { it.text }
    val cited = answers.flatMap { it.cited }
    val id = answers.firstOrNull()?.id.orEmpty()
    val idle = !model.writing
    var more by remember { mutableStateOf(false) }
    var formats by remember { mutableStateOf(false) }
    var models by remember { mutableStateOf(false) }
    Column {
        FlowRow(verticalArrangement = Arrangement.Center) {
            t.answers?.let { a ->
                Arrows(a, R.string.copilot_answer_previous, R.string.copilot_answer_next, "copilot-answers") { model.show(run = it) }
            }
            if (text.isNotEmpty()) {
                IconButton(onClick = { scope.launch { clipboard.setClipEntry(ClipEntry(ClipData.newPlainText("", model.copyText(text, cited)))) } },
                    modifier = Modifier.testTag("copilot-copy")) {
                    Icon(painterResource(R.drawable.ic_copy), stringResource(R.string.copilot_copy_answer), Modifier.size(20.dp))
                }
                val reading = aloud.reading == id
                IconButton(onClick = { aloud.toggle(id, text) }, modifier = Modifier.testTag("copilot-aloud")) {
                    Icon(painterResource(if (reading) R.drawable.ic_stop else R.drawable.ic_read_aloud),
                        stringResource(if (reading) R.string.copilot_stop_reading else R.string.copilot_read_aloud), Modifier.size(20.dp))
                }
            }
            if (idle && t.key > 0) {
                IconButton(onClick = { model.again(t.key) }, modifier = Modifier.testTag("copilot-again")) {
                    Icon(painterResource(R.drawable.ic_again), stringResource(R.string.copilot_again), Modifier.size(20.dp))
                }
            }
            if (steps != CopilotSteps.HIDDEN && t.summary.isNotEmpty()) {
                TextButton(onClick = { model.summary = t.key }, modifier = Modifier.testTag("copilot-summary-open")) { Text(stringResource(R.string.copilot_summary)) }
            }
            Box {
                IconButton(onClick = { more = true }, modifier = Modifier.testTag("copilot-more")) {
                    Icon(painterResource(R.drawable.ic_more_horizontal), stringResource(R.string.copilot_tools), Modifier.size(20.dp))
                }
                DropdownMenu(more, onDismissRequest = { more = false }) {
                    if (text.isNotEmpty() && t.run > 0) {
                        DropdownMenuItem(text = { Text(stringResource(R.string.copilot_save_as)) }, onClick = { more = false; formats = true },
                            leadingIcon = { Icon(painterResource(R.drawable.ic_save), null) }, modifier = Modifier.testTag("copilot-save-as"))
                    }
                    if (idle && t.key > 0 && model.prefs.models.size > 1) {
                        DropdownMenuItem(text = { Text(stringResource(R.string.copilot_another_model)) }, onClick = { more = false; models = true },
                            leadingIcon = { Icon(painterResource(R.drawable.ic_copilot), null) }, modifier = Modifier.testTag("copilot-another-model"))
                    }
                    if (idle && !isLast && t.key > 0) {
                        DropdownMenuItem(text = { Text(stringResource(R.string.copilot_branch)) }, onClick = { more = false; model.branchFrom(t.key) },
                            leadingIcon = { Icon(painterResource(R.drawable.ic_branch), null) }, modifier = Modifier.testTag("copilot-branch"))
                    }
                    if (steps == CopilotSteps.HIDDEN && t.summary.isNotEmpty()) {
                        DropdownMenuItem(text = { Text(stringResource(R.string.copilot_summary)) }, onClick = { more = false; model.summary = t.key })
                    }
                }
                DropdownMenu(formats, onDismissRequest = { formats = false }) {
                    SAVE_FORMATS.forEach { (format, label) ->
                        DropdownMenuItem(text = { Text(stringResource(label)) }, onClick = { formats = false; model.saveAnswer(t.run, format) },
                            modifier = Modifier.testTag("copilot-save:$format"))
                    }
                }
                DropdownMenu(models, onDismissRequest = { models = false }) {
                    model.prefs.models.forEach { m ->
                        DropdownMenuItem(text = { Text(m.name) }, onClick = { models = false; model.again(t.key, m.name) })
                    }
                }
            }
        }
        if (t.model.isNotEmpty()) {
            Text(t.model, style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(start = 12.dp).testTag("copilot-model-used"))
        }
    }
}

/** The formats an answer is saved in (the web's SaveAs.tsx). */
private val SAVE_FORMATS = listOf(
    "md" to R.string.copilot_markdown,
    "pdf" to R.string.copilot_pdf,
    "docx" to R.string.copilot_docx,
    "pptx" to R.string.copilot_pptx,
    "xlsx" to R.string.copilot_xlsx,
)

/** Show steps: Listed. The steps and thoughts in place, the live one last. */
@Composable
private fun ListedSteps(p: CopilotPart.Activity, live: Boolean, onOpen: () -> Unit) {
    Column(Modifier.fillMaxWidth().clickable(onClick = onOpen).testTag("copilot-steps")) {
        p.rows.forEach { r ->
            val words = when (r) {
                is CopilotSummaryRow.Step -> r.title
                is CopilotSummaryRow.Thought -> r.first
                CopilotSummaryRow.Thinking -> stringResource(R.string.copilot_thinking)
            }
            Row(Modifier.padding(vertical = 3.dp), verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.size(5.dp).background(MaterialTheme.colorScheme.outline, CircleShape))
                Text(words, Modifier.padding(start = 10.dp), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        if (live && p.rows.isEmpty()) Dots()
    }
}

/** The sources an answer cites, as chips in the order cited; a tap shows
 *  the source ([SourceSheet]), as a citation's number does. */
@Composable
private fun Sources(cited: List<CopilotSource>, onShow: (CopilotSource) -> Unit) {
    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        cited.forEach { s ->
            AssistChip(
                onClick = { onShow(s) },
                label = { Text("${s.n}  ${s.title}", maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.widthIn(max = 220.dp)) },
                leadingIcon = { Icon(painterResource(if (s.kind == "web") R.drawable.ic_globe else R.drawable.ic_file), null, Modifier.size(16.dp)) },
                modifier = Modifier.testTag("copilot-source"),
            )
        }
    }
}

/**
 * A cited source, before it opens (Maintainer, 2026-12-07, as the web's card:
 * a tap on a citation no longer opens at once): its number and kind, its
 * title, where it is, and Open.
 */
@Composable
private fun SourceSheet(s: CopilotSource, onOpen: () -> Unit, onDismiss: () -> Unit) {
    ModalBottomSheet(onDismissRequest = onDismiss) {
        Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp).padding(bottom = 24.dp).testTag("copilot-source-sheet"),
            verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Icon(painterResource(if (s.kind == "web") R.drawable.ic_globe else R.drawable.ic_file), null, Modifier.size(18.dp))
                Text("${s.n}  ${stringResource(kindName(s.kind))}", style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            Text(s.title, style = MaterialTheme.typography.titleMedium, modifier = Modifier.testTag("copilot-source-title"))
            if (s.detail.isNotEmpty()) Text(s.detail, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            Button(onClick = onOpen, enabled = s.link.isNotEmpty(), modifier = Modifier.fillMaxWidth().testTag("copilot-source-open")) {
                Text(stringResource(R.string.open))
            }
        }
    }
}

/** A source's kind in a word, as the web's list names it. */
private fun kindName(kind: String): Int = when (kind) {
    "file" -> R.string.copilot_kind_file
    "folder" -> R.string.copilot_kind_folder
    "mail" -> R.string.copilot_kind_mail
    "event" -> R.string.copilot_kind_event
    "contact" -> R.string.copilot_kind_contact
    "task" -> R.string.copilot_kind_task
    "page" -> R.string.copilot_kind_page
    "item" -> R.string.copilot_kind_item
    "board", "card" -> R.string.copilot_kind_board
    "web" -> R.string.copilot_kind_web
    "paper" -> R.string.copilot_kind_paper
    else -> R.string.copilot_kind_source
}

private fun sourceOf(t: CopilotTurn, n: Int): CopilotSource? =
    t.parts.filterIsInstance<CopilotPart.Answer>().flatMap { it.cited }.firstOrNull { it.n.toInt() == n }
