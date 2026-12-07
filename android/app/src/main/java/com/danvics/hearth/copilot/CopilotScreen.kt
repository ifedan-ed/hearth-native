@file:OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class, androidx.compose.material3.ExperimentalMaterial3Api::class)

package com.danvics.hearth.copilot

import android.content.ClipData
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.RadioButton
import androidx.compose.material3.AssistChip
import androidx.compose.material3.Button
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.InputChip
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.ClipEntry
import androidx.compose.ui.platform.LocalClipboard
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.app.Timings
import com.danvics.hearth.core.CopilotChat
import com.danvics.hearth.core.CopilotPart
import com.danvics.hearth.core.CopilotSource
import com.danvics.hearth.core.CopilotSteps
import com.danvics.hearth.core.CopilotTurn
import com.danvics.hearth.ui.HearthTopBar
import com.danvics.hearth.ui.hearthColours
import kotlinx.coroutines.launch
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.material3.FilledTonalButton

/**
 * The Copilot (plan section 7): its chats and the chat open. Phones show
 * one at a time (the chat first; its bar's Chats button shows the list);
 * tablets show the list beside the chat. [onLink] opens a Hearth link in
 * the app (a source, Show in Files); [pickFile] asks for a file of Files
 * to attach (its id comes back to the model).
 */
@Composable
fun CopilotPlace(
    model: CopilotModel,
    wide: Boolean,
    onBack: (() -> Unit)?,
    onLink: (String) -> Unit,
    pickFile: (onPick: (Long) -> Unit) -> Unit,
) {
    // Phones: the list shown over the chat.
    var listing by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(model) { if (model.chat == null) model.newChat() }
    if (wide) {
        Row(Modifier.fillMaxSize()) {
            Box(Modifier.width(300.dp).fillMaxHeight()) {
                ChatList(model, onBack = onBack, onOpen = model::open)
            }
            VerticalDivider(color = MaterialTheme.colorScheme.outlineVariant)
            Box(Modifier.weight(1f).fillMaxHeight()) { Chat(model, wide = true, onBack = null, onList = null, onLink, pickFile) }
        }
    } else if (listing) {
        BackHandler { listing = false }
        ChatList(model, onBack = { listing = false }, onOpen = { model.open(it); listing = false })
    } else {
        if (onBack != null) BackHandler(onBack = onBack)
        Chat(model, wide = false, onBack = onBack, onList = { Timings.start(CopilotModel.LIST_SPAN); model.reload(); listing = true }, onLink, pickFile)
    }
}

/** The chats, pinned first then newest, read from the device at once. */
@Composable
private fun ChatList(model: CopilotModel, onBack: (() -> Unit)?, onOpen: (Long) -> Unit) {
    var confirm by remember { mutableStateOf<CopilotChat?>(null) }
    Column(Modifier.fillMaxSize().statusBarsPadding()) {
        HearthTopBar(stringResource(R.string.copilot_chats), onBack = onBack) {
            IconButton(onClick = { model.newChat(); onOpen(0) }, modifier = Modifier.testTag("copilot-new")) {
                Icon(painterResource(R.drawable.ic_compose), stringResource(R.string.copilot_new_chat))
            }
        }
        if (model.chats.isEmpty()) {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                Text(stringResource(R.string.copilot_no_chats), color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            return@Column
        }
        LazyColumn(Modifier.fillMaxSize().testTag("copilot-chats").drawWithContent { drawContent(); Timings.end(CopilotModel.LIST_SPAN) }) {
            items(model.chats, key = { it.id }) { c ->
                val selected = model.chat == c.id
                ListItem(
                    headlineContent = { Text(c.title.ifEmpty { stringResource(R.string.copilot_new_chat) }, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                    leadingContent = if (c.pinned) ({ Icon(painterResource(R.drawable.ic_pin), null, Modifier.size(18.dp)) }) else null,
                    trailingContent = {
                        IconButton(onClick = { confirm = c }) { Icon(painterResource(R.drawable.ic_delete), stringResource(R.string.delete), Modifier.size(20.dp)) }
                    },
                    colors = ListItemDefaults.colors(containerColor = if (selected) hearthColours.fillStrong else Color.Transparent),
                    modifier = Modifier.clickable { onOpen(c.id) }.testTag("copilot-chat:${c.title}"),
                )
            }
        }
    }
    confirm?.let { c ->
        androidx.compose.material3.AlertDialog(
            onDismissRequest = { confirm = null },
            title = { Text(stringResource(R.string.delete_confirm, c.title)) },
            confirmButton = { TextButton(onClick = { model.delete(c.id); confirm = null }) { Text(stringResource(R.string.delete)) } },
            dismissButton = { TextButton(onClick = { confirm = null }) { Text(stringResource(com.danvics.hearth.shared.R.string.cancel)) } },
        )
    }
}

/** The chat open: its turns, the answer drawn as it streams, the field. */
@Composable
private fun Chat(
    model: CopilotModel,
    wide: Boolean,
    onBack: (() -> Unit)?,
    onList: (() -> Unit)?,
    onLink: (String) -> Unit,
    pickFile: (onPick: (Long) -> Unit) -> Unit,
) {
    val list = rememberLazyListState()
    val scope = rememberCoroutineScope()
    val turns = model.turns
    val last = turns.lastOrNull()
    // The newest words stay in view as they arrive only while the person is
    // at the end (within about a line): scrolling up stops it until they
    // come back down or tap Jump to latest (Maintainer, 2026-12-07: the answer
    // kept pulling him down while he read above). A new question goes to
    // the end once; nothing else moves the chat.
    var follows by remember { mutableStateOf(true) }
    var newBelow by remember { mutableStateOf(false) }
    // The person has moved the chat since it last followed.
    var touched by remember { mutableStateOf(false) }
    val line = with(androidx.compose.ui.platform.LocalDensity.current) { 40.dp.roundToPx() }
    val atEnd by remember {
        derivedStateOf {
            val info = list.layoutInfo
            val lastShown = info.visibleItemsInfo.lastOrNull()
            lastShown == null || (lastShown.index == info.totalItemsCount - 1 &&
                lastShown.offset + lastShown.size <= info.viewportEndOffset - info.afterContentPadding + line)
        }
    }
    LaunchedEffect(list) {
        list.interactionSource.interactions.collect { i ->
            if (i is androidx.compose.foundation.interaction.DragInteraction.Start) touched = true
        }
    }
    LaunchedEffect(list) {
        snapshotFlow { atEnd }.collect { end ->
            if (!touched) return@collect
            follows = end
            if (end) {
                // Back at the end by the person's own hand: following again.
                touched = false
                newBelow = false
            }
        }
    }
    LaunchedEffect(turns.size) {
        if (turns.isEmpty()) return@LaunchedEffect
        follows = true
        touched = false
        newBelow = false
        list.toEnd(turns.size)
    }
    LaunchedEffect(last?.parts?.size, (last?.parts?.lastOrNull() as? CopilotPart.Answer)?.text?.length) {
        if (turns.isEmpty()) return@LaunchedEffect
        if (follows) list.toEnd(turns.size) else if (model.writing) newBelow = true
    }
    Column(Modifier.fillMaxSize().statusBarsPadding().imePadding()) {
        HearthTopBar(model.title.ifEmpty { stringResource(R.string.copilot) }, onBack = onBack, backTag = "copilot-back") {
            if (onList != null) {
                IconButton(onClick = onList, modifier = Modifier.testTag("copilot-list")) {
                    Icon(painterResource(R.drawable.ic_history), stringResource(R.string.copilot_chats))
                }
            }
            IconButton(onClick = model::newChat, modifier = Modifier.testTag("copilot-new-chat")) {
                Icon(painterResource(R.drawable.ic_compose), stringResource(R.string.copilot_new_chat))
            }
        }
        Box(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.TopCenter) {
            LazyColumn(
                Modifier.widthIn(max = 760.dp).fillMaxSize().testTag("copilot-turns"),
                state = list,
                contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 16.dp, vertical = 8.dp),
                verticalArrangement = Arrangement.spacedBy(20.dp),
            ) {
                item(key = "older") {
                    if (model.more) {
                        TextButton(onClick = model::older, modifier = Modifier.fillMaxWidth()) { Text(stringResource(R.string.copilot_more)) }
                    }
                }
                items(turns, key = { it.key }) { t -> TurnView(model, t, isLast = t === last, onLink = onLink) }
            }
        }
        if (!follows && newBelow) {
            Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                FilledTonalButton(
                    onClick = {
                        follows = true
                        touched = false
                        newBelow = false
                        scope.launch { list.toEnd(turns.size) }
                    },
                    modifier = Modifier.testTag("copilot-jump"),
                ) { Text(stringResource(R.string.copilot_jump)) }
            }
        }
        Composer(model, pickFile)
    }
    val open = model.summary
    if (open != null) {
        val t = turns.firstOrNull { it.key == open }
        if (t == null) {
            model.summary = null
        } else {
            SummarySheet(t.summary, wide, onClose = { model.summary = null })
        }
    }
}

/** One turn: the question, then its answer's parts as Show steps says. */
@Composable
private fun TurnView(model: CopilotModel, t: CopilotTurn, isLast: Boolean, onLink: (String) -> Unit) {
    val steps = model.prefs.steps
    val clipboard = LocalClipboard.current
    val scope = rememberCoroutineScope()
    // The turn being written: a stream's update ends its span as its frame
    // is drawn (the item's own layer; the list's draw does not run again).
    val drawn = if (isLast) Modifier.drawWithContent { drawContent(); Timings.end(CopilotModel.DRAWN_SPAN) } else Modifier
    // A citation tapped: its source in a small sheet, with Open.
    var source by remember { mutableStateOf<CopilotSource?>(null) }
    source?.let { s -> SourceSheet(s, onOpen = { source = null; if (s.link.isNotEmpty()) onLink(s.link) }, onDismiss = { source = null }) }
    Column(Modifier.fillMaxWidth().then(drawn).testTag("copilot-turn"), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        // The question, on the trailing side.
        Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.End) {
            Surface(shape = RoundedCornerShape(20.dp), color = hearthColours.fill, modifier = Modifier.widthIn(max = 560.dp)) {
                // Selectable in place, as the answer is.
                SelectionContainer {
                    Text(t.question, Modifier.padding(horizontal = 16.dp, vertical = 10.dp), style = MaterialTheme.typography.bodyLarge)
                }
            }
            if (t.attachments.isNotEmpty()) {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.padding(top = 6.dp)) {
                    t.attachments.forEach { name ->
                        AssistChip(onClick = {}, label = { Text(name, maxLines = 1, overflow = TextOverflow.Ellipsis) }, leadingIcon = { Icon(painterResource(R.drawable.ic_attach), null, Modifier.size(16.dp)) })
                    }
                }
            }
        }
        val answered = t.parts.any { it is CopilotPart.Answer }
        // While it works: the one live line (Summary), or the dots alone.
        val working = t.working
        if (t.live && working != null) {
            when (steps) {
                CopilotSteps.HIDDEN -> if (!answered) Dots()
                CopilotSteps.SUMMARY -> WorkingLine(working) { model.summary = t.key }
                CopilotSteps.LISTED -> Unit
            }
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
                is CopilotPart.Proposal -> ProposalCard(p.proposal, enabled = !model.writing) { yes -> model.decide(t.key, p.proposal.id, yes) }
            }
        }
        if (t.error.isNotEmpty()) {
            Text(t.error, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("copilot-error"))
        }
        // The answer's actions, once it is done.
        if (!t.live) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                val text = t.parts.filterIsInstance<CopilotPart.Answer>().joinToString("\n\n") { it.text }
                if (text.isNotEmpty()) {
                    IconButton(onClick = { scope.launch { clipboard.setClipEntry(ClipEntry(ClipData.newPlainText("", text))) } }) {
                        Icon(painterResource(R.drawable.ic_copy), stringResource(R.string.copilot_copy), Modifier.size(20.dp))
                    }
                }
                if (isLast && !model.writing) {
                    IconButton(onClick = { model.again(t.key) }, modifier = Modifier.testTag("copilot-again")) {
                        Icon(painterResource(R.drawable.ic_again), stringResource(R.string.copilot_again), Modifier.size(20.dp))
                    }
                }
                if (steps != CopilotSteps.HIDDEN && t.summary.isNotEmpty()) {
                    TextButton(onClick = { model.summary = t.key }, modifier = Modifier.testTag("copilot-summary-open")) { Text(stringResource(R.string.copilot_summary)) }
                }
                if (t.unfinished && isLast && !model.writing) {
                    TextButton(onClick = { model.goOn(t.key) }, modifier = Modifier.testTag("copilot-go-on")) { Text(stringResource(R.string.copilot_go_on)) }
                }
            }
        }
    }
}

/** Show steps: Listed. The steps and thoughts in place, the live one last. */
@Composable
private fun ListedSteps(p: CopilotPart.Activity, live: Boolean, onOpen: () -> Unit) {
    Column(Modifier.fillMaxWidth().clickable(onClick = onOpen).testTag("copilot-steps")) {
        p.rows.forEach { r ->
            val words = when (r) {
                is com.danvics.hearth.core.CopilotSummaryRow.Step -> r.title
                is com.danvics.hearth.core.CopilotSummaryRow.Thought -> r.first
                com.danvics.hearth.core.CopilotSummaryRow.Thinking -> stringResource(R.string.copilot_thinking)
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

/** The field: files attached, Attach, the model, Send (Stop while it writes). */
@Composable
private fun Composer(model: CopilotModel, pickFile: (onPick: (Long) -> Unit) -> Unit) {
    var text by rememberSaveable { mutableStateOf("") }
    // Words Hearth refused come back to the field.
    LaunchedEffect(model.returned) {
        model.returned?.let { if (text.isEmpty()) text = it; model.returned = null }
    }
    var models by remember { mutableStateOf(false) }
    // Sent: the keyboard goes and the field lets go of the focus (as on
    // iOS), so the answer has the screen to stream on and a long press in
    // it can take the focus its selection's menu needs.
    val keyboard = androidx.compose.ui.platform.LocalSoftwareKeyboardController.current
    val focus = androidx.compose.ui.platform.LocalFocusManager.current
    Column(Modifier.fillMaxWidth().navigationBarsPadding().padding(horizontal = 12.dp, vertical = 8.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Surface(Modifier.widthIn(max = 760.dp).fillMaxWidth(), shape = RoundedCornerShape(24.dp), color = hearthColours.fill) {
            Column(Modifier.padding(6.dp)) {
                if (model.attached.isNotEmpty()) {
                    FlowRow(Modifier.padding(horizontal = 8.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        model.attached.forEach { a ->
                            InputChip(
                                selected = false, onClick = { model.unattach(a) },
                                label = { Text(a.name, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.widthIn(max = 180.dp)) },
                                trailingIcon = { Icon(painterResource(R.drawable.ic_close), stringResource(R.string.close), Modifier.size(16.dp)) },
                            )
                        }
                    }
                }
                TextField(
                    text, { text = it },
                    placeholder = { Text(stringResource(R.string.copilot_ask)) },
                    modifier = Modifier.fillMaxWidth().testTag("copilot-field"),
                    maxLines = 6,
                    colors = TextFieldDefaults.colors(
                        focusedContainerColor = Color.Transparent, unfocusedContainerColor = Color.Transparent,
                        focusedIndicatorColor = Color.Transparent, unfocusedIndicatorColor = Color.Transparent,
                    ),
                )
                Row(verticalAlignment = Alignment.CenterVertically) {
                    IconButton(onClick = { pickFile(model::attach) }, modifier = Modifier.testTag("copilot-attach")) {
                        Icon(painterResource(R.drawable.ic_attach), stringResource(R.string.copilot_attach))
                    }
                    // The model, as the web offers it: when there is a choice.
                    if (model.prefs.models.size > 1) {
                        Box {
                            TextButton(onClick = { models = true }, modifier = Modifier.testTag("copilot-model")) {
                                Text(model.effectiveModel.ifEmpty { stringResource(R.string.copilot_model) }, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.widthIn(max = 180.dp))
                                Icon(painterResource(R.drawable.ic_chevron_down), null, Modifier.size(16.dp))
                            }
                            DropdownMenu(models, onDismissRequest = { models = false }) {
                                model.prefs.models.forEach { m ->
                                    DropdownMenuItem(
                                        text = { Text(m.name) },
                                        trailingIcon = if (m.name == model.effectiveModel) ({ Icon(painterResource(R.drawable.ic_check), null) }) else null,
                                        onClick = { model.model = m.name; models = false },
                                    )
                                }
                            }
                        }
                    }
                    Spacer(Modifier.weight(1f))
                    if (model.writing) {
                        FilledIconButton(onClick = model::stop, modifier = Modifier.testTag("copilot-stop")) {
                            Icon(painterResource(R.drawable.ic_stop_filled), stringResource(R.string.copilot_stop))
                        }
                    } else {
                        FilledIconButton(
                            onClick = { model.send(text); text = ""; keyboard?.hide(); focus.clearFocus() },
                            enabled = text.isNotBlank(),
                            modifier = Modifier.testTag("copilot-send"),
                        ) { Icon(painterResource(R.drawable.ic_send), stringResource(R.string.copilot_send)) }
                    }
                }
            }
        }
    }
}

/** Settings' Show steps: Summary, Listed, Hidden. */
@Composable
fun ShowStepsRow(model: CopilotModel) {
    val options = listOf(
        CopilotSteps.SUMMARY to R.string.copilot_steps_summary,
        CopilotSteps.LISTED to R.string.copilot_steps_listed,
        CopilotSteps.HIDDEN to R.string.copilot_steps_hidden,
    )
    // Radio rows, one under another: every word fits at any text size, the
    // mark shows the choice besides the colour, and each row says it is a
    // radio button and whether it is chosen.
    Column(Modifier.fillMaxWidth().padding(vertical = 8.dp).testTag("copilot-show-steps")) {
        Text(
            stringResource(R.string.copilot_show_steps),
            style = MaterialTheme.typography.bodyLarge,
            modifier = Modifier.padding(horizontal = 16.dp).padding(bottom = 4.dp),
        )
        Column(Modifier.selectableGroup()) {
            options.forEach { (s, label) ->
                val chosen = model.prefs.steps == s
                Row(
                    Modifier
                        .fillMaxWidth()
                        .heightIn(min = 48.dp)
                        .selectable(selected = chosen, onClick = { model.setSteps(s) }, role = Role.RadioButton)
                        .padding(horizontal = 16.dp)
                        .testTag("copilot-steps:${s.name.lowercase()}"),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    RadioButton(selected = chosen, onClick = null)
                    Text(stringResource(label), style = MaterialTheme.typography.bodyLarge, modifier = Modifier.padding(start = 16.dp))
                }
            }
        }
    }
}

/** The Copilot's button for the bars of Home, Files, Notes and the Library. */
@Composable
fun CopilotButton(onClick: () -> Unit) {
    IconButton(onClick = onClick, modifier = Modifier.testTag("copilot")) {
        Icon(painterResource(R.drawable.ic_copilot), stringResource(R.string.copilot))
    }
}

/** To the chat's very end: the last turn, then to its foot (a long answer
 *  is taller than the screen, and its newest words are at its foot). */
private suspend fun androidx.compose.foundation.lazy.LazyListState.toEnd(lastIndex: Int) {
    scrollToItem(lastIndex)
    scrollBy(100_000f)
}
