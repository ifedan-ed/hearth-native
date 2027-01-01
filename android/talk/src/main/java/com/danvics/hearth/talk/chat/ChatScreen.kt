package com.danvics.hearth.talk.chat

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsTopHeight
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.list.Pictures
import com.danvics.hearth.talk.list.pictureKey
import com.danvics.hearth.talk.model.Body
import com.danvics.hearth.talk.model.Link
import com.danvics.hearth.talk.model.Message
import com.danvics.hearth.talk.model.plainText
import com.danvics.hearth.talk.model.Room
import com.danvics.hearth.talk.model.RoomKind
import com.danvics.hearth.talk.model.Times
import com.danvics.hearth.talk.platform.VoicePlayer
import com.danvics.hearth.talk.platform.Links
import com.danvics.hearth.talk.platform.VoiceRecorder
import com.danvics.hearth.talk.ui.Avatar
import com.danvics.hearth.talk.ui.FilePicture
import com.danvics.hearth.talk.ui.dayText
import com.danvics.hearth.talk.ui.talkColours
import kotlinx.coroutines.launch

/** The reactions offered on a long press (the web's quick six). */
val QuickReactions = listOf("👍", "❤️", "😂", "😮", "😢", "🙏")

/**
 * One chat (docs/design.md, Hearth Talk): the header (back, photo, name
 * and presence, video and call), the column of messages on the chat's
 * ground, and one floating bar: attach, the field with the camera inside,
 * and the microphone (hold to record) that becomes Send while there is
 * text. The bar rides on the keyboard (imePadding), so the field is never
 * under it.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ChatScreen(
    model: ChatModel,
    times: Times,
    pictures: Pictures,
    rooms: () -> List<Room>,
    showBack: Boolean,
    onBack: () -> Unit,
    onCall: (video: Boolean) -> Unit,
    onAttach: () -> Unit,
    onCamera: () -> Unit,
    /** The call buttons take a press; dimmed for a moment after a call, when
     *  they do not (OnCall). */
    mayDial: Boolean,
) {
    val ui by model.ui.collectAsState()
    val c = talkColours
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    val player = remember { VoicePlayer() }
    val recorder = remember { VoiceRecorder(context) }
    val playing by player.playing.collectAsState()
    // The chat's voice notes, one after another (VoiceRun).
    val voiceRun = remember(model) {
        com.danvics.hearth.talk.platform.VoiceRun(player, scope, model::attachment, model::voiceStarted, model::voiceStopped, model::nextVoice)
    }
    // The message held, with its links (its sheet's Open, Copy and Share).
    var acting by remember { mutableStateOf<ChatItem.Bubble?>(null) }
    // The header's and the bottom bar's heights as laid out: the column
    // keeps that much clear at its ends, so the first message starts
    // below the header and the newest stands above the bar whatever
    // they hold (a pinned bar, a reply's quote, several lines, large text).
    var headerPx by remember { mutableIntStateOf(0) }
    var barPx by remember { mutableIntStateOf(0) }
    val density = androidx.compose.ui.platform.LocalDensity.current
    var laterMenu by remember { mutableStateOf(false) }
    var laterCustom by remember { mutableStateOf(false) }
    var laterList by remember { mutableStateOf(false) }
    var forwarding by remember { mutableStateOf<Message?>(null) }
    var deleting by remember { mutableStateOf<Message?>(null) }
    var deletingSelected by remember { mutableStateOf(false) }
    // The picker sheet over the composer, at a tab and with words.
    var picking by remember { mutableStateOf<PickerModel?>(null) }
    // A note playing stops when the chat goes.
    androidx.compose.runtime.DisposableEffect(Unit) { onDispose { player.stop() } }

    var forwardingSelected by remember { mutableStateOf(false) }
    val origin = com.danvics.hearth.talk.platform.LocalHearthOrigin.current
    val actions = remember(model, origin) {
        BubbleActions(
            onLongPress = { acting = it },
            onReply = model::replyTo,
            onView = model::view,
            onOpen = { m -> scope.launch { runCatching { openFile(context, model.attachment(m), mediaOf(m)) } } },
            onPlay = { m -> voiceRun.tap(m) },
            onRetry = model::retry,
            onReact = model::react,
            picture = { m -> runCatching { model.attachment(m) }.getOrNull() },
            onThread = model::openThread,
            onToggle = model::toggleSelect,
            onLink = { link -> Links.open(context, link, origin) },
            onTranscribe = model::transcribeLater,
            previewPicture = { m -> runCatching { model.previewPicture(m) }.getOrNull() },
        )
    }
    val list = rememberLazyListState()
    LaunchedEffect(model) { model.watchStream() }
    // The newest is at the bottom (a reversed column); reaching the oldest
    // shown asks for the next page.
    val atTop by remember { derivedStateOf { list.layoutInfo.visibleItemsInfo.lastOrNull()?.index == list.layoutInfo.totalItemsCount - 1 } }
    LaunchedEffect(atTop) { if (atTop) model.loadOlder() }
    // A message sent, or one arriving while the newest was in view, goes
    // to the bottom. Whether the newest was in view is taken from the last
    // layout of the same items: when items arrive, the column keeps the
    // item at its foot in place (the batch lands below it, out of view),
    // so the layout after the change cannot say where the person was, and
    // the effect below may run before or after that layout. The person's
    // own scrolling changes no count, so it is what moves `following`.
    var following by remember { mutableStateOf(true) }
    LaunchedEffect(list) {
        var countWas = -1
        snapshotFlow { list.layoutInfo.let { it.totalItemsCount to (it.visibleItemsInfo.firstOrNull()?.index == 0) } }
            .collect { (count, atFoot) ->
                if (count == countWas) following = atFoot
                countWas = count
            }
    }
    // The voice note playing stays in view (a run moves down the chat).
    LaunchedEffect(ui.playingVoice) {
        val key = ui.playingVoice ?: return@LaunchedEffect
        val i = ui.items.asReversed().indexOfFirst { it.id == key }
        if (i >= 0 && list.layoutInfo.visibleItemsInfo.none { it.index == i }) list.animateScrollToItem(i)
    }
    val newestItem = ui.items.lastOrNull()
    if (headerPx > 0 && barPx > 0 && !ui.details &&
        ui.viewing == null && ui.thread == null && ui.finding == null && !laterList && picking == null &&
        forwarding == null && acting == null && !forwardingSelected && !laterMenu && !laterCustom &&
        androidx.compose.ui.platform.LocalWindowInfo.current.isWindowFocused
    ) {
        VisibleReceipt(model, ui.items, list)
    }
    LaunchedEffect(newestItem?.id) {
        val ownSend = (newestItem as? ChatItem.Bubble)?.message?.own == true
        if (following || ownSend) list.scrollToItem(0)
    }

    BackHandler(enabled = ui.viewing != null) { model.view(null) }
    BackHandler(enabled = ui.selected != null && ui.viewing == null) { model.endSelect() }
    BackHandler(enabled = ui.editing != null && ui.selected == null && ui.viewing == null) { model.cancelEdit() }
    // The pinned bar's message, scrolled to when it is among those loaded.
    val jumpTo: (Message) -> Unit = { m ->
        val i = ui.items.asReversed().indexOfFirst { it.id == m.key }
        if (i >= 0) scope.launch { list.animateScrollToItem(i) }
    }
    // A bubble is at most four fifths of the column (and no wider than a
    // comfortable line on a tablet).
    var columnPx by remember { mutableIntStateOf(0) }
    val bubbleMax = with(density) { if (columnPx == 0) 300.dp else minOf(columnPx * 0.8f, 560.dp.toPx()).toDp() }
    Box(Modifier.fillMaxSize().background(c.ground).onSizeChanged { columnPx = it.width }.testTag("chat")) {
        val reversed = remember(ui.items) { ui.items.asReversed() }
        val voiceWords = remember(ui.words, ui.transcribing, ui.played) { VoiceWords(ui.words, ui.transcribing, model::canTranscribe, model::voicePlayed) }
        androidx.compose.runtime.CompositionLocalProvider(LocalBubbleMax provides bubbleMax, LocalVoiceWords provides voiceWords) {
        LazyColumn(
            Modifier.fillMaxSize().imePadding().testTag("messages"),
            state = list,
            reverseLayout = true,
            contentPadding = with(density) { PaddingValues(top = headerPx.toDp(), bottom = barPx.toDp() + 12.dp + navBarHeight()) },
        ) {
            items(reversed, key = { it.id }, contentType = { it::class }) { item ->
                when (item) {
                    is ChatItem.DayLine -> DayPill(dayText(item.day))
                    is ChatItem.Bubble -> BubbleItem(item, playing, actions, times::clock, selected = ui.selected?.let { item.id in it })
                }
            }
        }
        }
        Column(Modifier.fillMaxWidth().onSizeChanged { headerPx = it.height }) {
            val selected = ui.selected
            if (selected != null) {
                @Suppress("DEPRECATION") val clipboard = LocalClipboardManager.current
                SelectionBar(
                    count = selected.size,
                    onClose = model::endSelect,
                    onCopy = { clipboard.setText(AnnotatedString(model.selectedText())); model.endSelect() },
                    onForward = { forwardingSelected = true },
                    onDelete = { deletingSelected = true },
                )
            } else if (ui.finding != null) {
                FindBar(ui.finding.orEmpty(), model::find)
            } else Header(ui, pictures, showBack, onBack, mayDial, onCall, onDetails = { model.showDetails(true) }, onFind = { model.find("") })
            if (ui.pins.isNotEmpty() && ui.finding == null) {
                PinnedBar(ui.pins, ui.pinShown) {
                    ui.pins.getOrNull(ui.pinShown)?.let { p -> jumpTo(p.message) }
                    model.nextPin()
                }
            }
            if (selected == null && ui.finding == null) TopFade()
        }
        // Measured inside the bars' and the keyboard's padding: the bar alone.
        // The column fades into the ground behind the floating composer and
        // is hidden under the system's bar below it.
        Column(
            Modifier.align(Alignment.BottomCenter).fillMaxWidth()
                .background(androidx.compose.ui.graphics.Brush.verticalGradient(0f to c.ground.copy(alpha = 0f), 0.5f to c.ground))
                .navigationBarsPadding().imePadding().onSizeChanged { barPx = it.height },
        ) {
            ui.editing?.let { EditBar(it, model::cancelEdit) }
            ui.replyTo?.let { ReplyBar(it) { model.replyTo(null) } }
            ComposerBar(
                ui.draft, model::setDraft, model::format, model::send, onAttach, onCamera,
                onPick = { tab, q -> picking = PickerModel(model.talkService, model.roomId, scope, tab, q) },
                recorder = recorder,
                onVoice = { n -> model.sendVoice(n.file.path, n.durationMs, n.waveform) },
                preview = ui.linkPreview, onDismissPreview = model::dismissPreview,
                onSendLater = if (ui.editing == null) ({ laterMenu = true }) else null,
            )
        }
        ui.viewing?.let { Viewer(it, actions) { model.view(null) } }
        if (ui.finding != null && ui.found.isNotEmpty()) {
            FoundList(ui.found) { m -> model.find(null); jumpTo(m) }
        }
        if (ui.details) {
            val detailsModel: DetailsModel = androidx.lifecycle.viewmodel.compose.viewModel(key = "details-${com.danvics.hearth.talk.platform.LocalTalkSession.current}-${model.roomId}") {
                DetailsModel(model.talkService, model.roomId)
            }
            DetailsScreen(detailsModel, pictures, onView = { m -> model.showDetails(false); model.view(m) }, onLeft = { model.showDetails(false); onBack() },
                onClose = { model.showDetails(false) }, onScheduled = { model.showDetails(false); laterList = true })
        }
        ui.thread?.let { root ->
            val threadModel: ThreadModel = androidx.lifecycle.viewmodel.compose.viewModel(key = "thread-${com.danvics.hearth.talk.platform.LocalTalkSession.current}-${model.roomId}-${root.key}") {
                ThreadModel(model.talkService, times, model.roomId, root.key)
            }
            ThreadScreen(threadModel, ui.room?.name.orEmpty(), actions, times) { model.openThread(null) }
        }
    }

    // Send later: the menu, a custom time, the chat's scheduled messages.
    if (laterMenu) {
        ModalBottomSheet(onDismissRequest = { laterMenu = false }, containerColor = c.low) {
            SendLaterMenu(ui.zone, ui.room?.scheduled ?: 0, onPick = { at -> laterMenu = false; model.schedule(at) },
                onCustom = { laterMenu = false; laterCustom = true }, onList = { laterMenu = false; laterList = true })
        }
    }
    if (laterCustom) LaterTimeDialog(ui.zone, null, onPick = { at -> laterCustom = false; model.schedule(at) }, onDismiss = { laterCustom = false })
    if (laterList) {
        val laterModel: LaterModel = androidx.lifecycle.viewmodel.compose.viewModel(key = "later-${com.danvics.hearth.talk.platform.LocalTalkSession.current}-${model.roomId}") {
            LaterModel(model.talkService, model.roomId)
        }
        ModalBottomSheet(onDismissRequest = { laterList = false }, containerColor = c.low) { ScheduledList(laterModel, ui.zone) }
    }
    picking?.let { p ->
        ModalBottomSheet(onDismissRequest = { picking = null }, containerColor = c.low) {
            PickerSheet(p) { picking = null }
        }
    }
    // What Send later came to, said once.
    val laterContext = LocalContext.current
    val laterSaid = when (val note = ui.laterNote) {
        is LaterNote.Scheduled -> stringResource(R.string.scheduled_for, laterWhen(note.atMs, ui.zone))
        is LaterNote.Failed -> stringResource(R.string.not_scheduled, note.message.ifEmpty { stringResource(com.danvics.hearth.shared.R.string.error_offline) })
        null -> null
    }
    LaunchedEffect(laterSaid) {
        val said = laterSaid ?: return@LaunchedEffect
        android.widget.Toast.makeText(laterContext, said, android.widget.Toast.LENGTH_SHORT).show()
        model.laterNoted()
    }

    // What could not be done with a file, a photo or a message forwarded.
    val notSent = stringResource(R.string.not_sent)
    LaunchedEffect(ui.problem) {
        val said = ui.problem ?: return@LaunchedEffect
        android.widget.Toast.makeText(laterContext, said.ifEmpty { notSent }, android.widget.Toast.LENGTH_LONG).show()
        model.said()
    }

    acting?.let { held ->
        val m = held.message
        @Suppress("DEPRECATION") val clipboard = LocalClipboardManager.current
        ModalBottomSheet(onDismissRequest = { acting = null }, containerColor = c.low) {
            ActionsSheet(
                m,
                links = held.links,
                onOpenLink = { link -> Links.open(context, link, origin); acting = null },
                onCopyLink = { link -> clipboard.setText(AnnotatedString(link.copy)); acting = null },
                onShareLink = { link -> Links.share(context, link); acting = null },
                inThread = ui.thread != null,
                onReact = { e -> model.react(m, e); acting = null },
                onReply = { if (ui.thread == null) model.replyTo(m); acting = null },
                onThread = { model.openThread(m); acting = null },
                onCopy = { (m.body as? Body.Text)?.let { clipboard.setText(AnnotatedString(it.text)) }; acting = null },
                onEdit = { model.edit(m); acting = null },
                onPin = { model.pin(m, !m.pinned); acting = null },
                onForward = { forwarding = m; acting = null },
                onSelect = { model.startSelect(m); acting = null },
                onDraft = if (ui.room?.standard == true && ui.room?.copilot == true && !m.own && m.body is Body.Text) {
                    { model.draft(m); acting = null }
                } else null,
                onDelete = { deleting = m; acting = null },
                onTranscribe = if (model.canTranscribe(m)) ({ model.transcribeLater(m); acting = null }) else null,
            )
        }
    }
    deleting?.let { m ->
        DeleteDialog(stringResource(R.string.delete_message), m.canDeleteForEveryone, onDismiss = { deleting = null }) { all ->
            deleting = null
            model.delete(m, all)
        }
    }
    if (deletingSelected) {
        val chosen = model.selectedMessages()
        DeleteDialog(
            pluralStringResource(R.plurals.delete_messages, chosen.size, chosen.size), chosen.all { it.canDeleteForEveryone },
            onDismiss = { deletingSelected = false },
        ) { all ->
            deletingSelected = false
            model.deleteSelected(all)
        }
    }
    forwarding?.let { m ->
        ModalBottomSheet(onDismissRequest = { forwarding = null }, containerColor = c.low) {
            ForwardSheet(rooms(), pictures) { to -> model.forward(m, listOf(to.id)); forwarding = null }
        }
    }
    if (forwardingSelected) {
        ModalBottomSheet(onDismissRequest = { forwardingSelected = false }, containerColor = c.low) {
            ForwardSheet(rooms(), pictures) { to -> model.forwardSelected(listOf(to.id)); forwardingSelected = false }
        }
    }
}

/** Find in chat: the field (Escape, or Close, ends it). */
@Composable
private fun FindBar(query: String, onQuery: (String?) -> Unit) {
    val c = talkColours
    BackHandler { onQuery(null) }
    Column(Modifier.fillMaxWidth().background(c.header).testTag("find-bar")) {
        Spacer(Modifier.windowInsetsTopHeight(WindowInsets.statusBars))
        Row(Modifier.fillMaxWidth().height(72.dp).padding(start = 16.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(painterResource(R.drawable.ic_search), null, tint = c.muted)
            Box(Modifier.weight(1f).padding(start = 12.dp), contentAlignment = Alignment.CenterStart) {
                if (query.isEmpty()) Text(stringResource(R.string.find_in_chat), fontSize = 17.sp, color = c.muted)
                BasicTextField(
                    query, { onQuery(it) }, singleLine = true,
                    textStyle = MaterialTheme.typography.bodyLarge.copy(color = c.text, fontSize = 17.sp), cursorBrush = SolidColor(c.accent),
                    modifier = Modifier.fillMaxWidth().testTag("find-field"),
                )
            }
            IconButton(onClick = { onQuery(null) }, modifier = Modifier.testTag("find-close")) {
                Icon(painterResource(R.drawable.ic_close), stringResource(R.string.close), tint = c.text)
            }
        }
    }
}

/** Find in chat's matches, newest first; a tap goes to the message. */
@Composable
private fun FoundList(found: List<Message>, onPick: (Message) -> Unit) {
    val c = talkColours
    LazyColumn(Modifier.fillMaxWidth().padding(top = 96.dp + statusBarHeight()).heightIn(max = 360.dp).background(c.low).testTag("found")) {
        items(found, key = { it.key }) { m ->
            Column(Modifier.fillMaxWidth().clickable { onPick(m) }.padding(horizontal = 16.dp, vertical = 10.dp).testTag("found:${m.key}")) {
                Text(m.senderName, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, color = c.accent, maxLines = 1)
                Text(pinnedLine(m), fontSize = 15.sp, color = c.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

/** Selecting: close, how many are chosen, and what to do with them. */
@Composable
private fun SelectionBar(count: Int, onClose: () -> Unit, onCopy: () -> Unit, onForward: () -> Unit, onDelete: () -> Unit) {
    val c = talkColours
    Column(Modifier.fillMaxWidth().background(c.header).testTag("selection")) {
        Spacer(Modifier.windowInsetsTopHeight(WindowInsets.statusBars))
        Row(Modifier.fillMaxWidth().height(72.dp).padding(start = 4.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = onClose, modifier = Modifier.testTag("selection-close")) {
                Icon(painterResource(R.drawable.ic_close), stringResource(R.string.cancel), tint = c.text)
            }
            Text(
                stringResource(R.string.selected, count), fontSize = 18.sp, fontWeight = FontWeight.Medium, color = c.text,
                modifier = Modifier.weight(1f).padding(start = 8.dp).testTag("selection-count"),
            )
            IconButton(onClick = onCopy, modifier = Modifier.testTag("selection-copy")) {
                Icon(painterResource(R.drawable.ic_copy), stringResource(R.string.copy), tint = c.text)
            }
            IconButton(onClick = onForward, modifier = Modifier.testTag("selection-forward")) {
                Icon(painterResource(R.drawable.ic_forward), stringResource(R.string.forward), tint = c.text)
            }
            IconButton(onClick = onDelete, modifier = Modifier.testTag("selection-delete")) {
                Icon(painterResource(R.drawable.ic_delete), stringResource(R.string.delete), tint = MaterialTheme.colorScheme.error)
            }
        }
    }
}

/** A day's name between two days' messages: a small centred pill. */
@Composable
internal fun DayPill(label: String) {
    val c = talkColours
    Box(Modifier.fillMaxWidth().padding(top = 12.dp, bottom = 4.dp), contentAlignment = Alignment.Center) {
        Text(
            label, fontSize = 12.5.sp, fontWeight = FontWeight.SemiBold, color = c.dayText, letterSpacing = 0.1.sp,
            modifier = Modifier.background(c.dayFill, RoundedCornerShape(50)).padding(horizontal = 10.dp, vertical = 4.dp).testTag("day"),
        )
    }
}

/** The chat's pinned messages as a slim bar under the header: a bar in the
 *  accent, "Pinned" ("Pinned n of m" when there are several) over the shown
 *  one's first line, a pin at the end; a tap goes to it and on to the next. */
@Composable
private fun PinnedBar(pins: List<com.danvics.hearth.talk.model.Pinned>, shown: Int, onTap: () -> Unit) {
    val c = talkColours
    val p = pins.getOrNull(shown) ?: return
    Row(
        // Grows with the text size (two lines at font scale 2 need more than 44 dp).
        Modifier.fillMaxWidth().heightIn(min = 44.dp).background(c.header).clickable(onClick = onTap)
            .padding(horizontal = 16.dp, vertical = 4.dp).testTag("pinned-bar"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.width(3.dp).height(30.dp).background(c.accent, RoundedCornerShape(3.dp)))
        Column(Modifier.weight(1f).padding(start = 10.dp)) {
            Text(
                if (pins.size > 1) stringResource(R.string.pinned_of, shown + 1, pins.size) else stringResource(R.string.pinned),
                fontSize = 12.sp, lineHeight = 16.sp, fontWeight = FontWeight.SemiBold, color = c.accent, maxLines = 1,
            )
            Text(
                pinnedLine(p.message), fontSize = 13.5.sp, lineHeight = 18.sp, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis,
                modifier = Modifier.testTag("pinned-text"),
            )
        }
        Icon(painterResource(R.drawable.ic_pin), null, Modifier.padding(start = 10.dp).size(16.dp), tint = c.muted)
    }
}

/** A pinned message's one line: a person's words without their Markdown marks. */
@Composable
private fun pinnedLine(m: Message): String = when (val b = m.body) {
    is Body.Text -> plainText(b.text)
    is Body.Photo -> if (b.caption.isEmpty()) stringResource(R.string.photo) else plainText(b.caption)
    is Body.Video -> if (b.caption.isEmpty()) stringResource(R.string.video) else plainText(b.caption)
    is Body.File -> b.media.name
    is Body.Voice -> stringResource(R.string.voice_message)
    is Body.Sticker -> stringResource(R.string.sticker)
    is Body.Gif -> b.title.ifEmpty { stringResource(R.string.gif) }
    else -> stringResource(R.string.message)
}

/** Editing one's own message: what it said, above the bar, with Cancel. */
@Composable
private fun EditBar(m: Message, onCancel: () -> Unit) {
    val c = talkColours
    Row(
        Modifier.padding(horizontal = 12.dp).padding(bottom = 6.dp).fillMaxWidth().shadow(2.dp, RoundedCornerShape(20.dp))
            .background(c.high, RoundedCornerShape(20.dp)).padding(start = 12.dp, top = 8.dp, bottom = 8.dp).testTag("edit-bar"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(painterResource(R.drawable.ic_edit), null, Modifier.size(20.dp), tint = c.accent)
        Column(Modifier.weight(1f).padding(start = 10.dp)) {
            Text(stringResource(R.string.editing), fontSize = 13.sp, fontWeight = FontWeight.SemiBold, color = c.accent, maxLines = 1)
            Text((m.body as? Body.Text)?.text.orEmpty(), fontSize = 14.sp, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        IconButton(onClick = onCancel, modifier = Modifier.testTag("edit-cancel")) {
            Icon(painterResource(R.drawable.ic_close), stringResource(R.string.cancel_edit), tint = c.muted)
        }
    }
}

@Composable
private fun statusBarHeight() = with(androidx.compose.ui.platform.LocalDensity.current) { WindowInsets.statusBars.getTop(this).toDp() }

@Composable
private fun navBarHeight() = with(androidx.compose.ui.platform.LocalDensity.current) { WindowInsets.navigationBars.getBottom(this).toDp() }

/** The chat's header over the column: back, photo, name and presence, video, call. */
@Composable
private fun Header(ui: ChatUi, pictures: Pictures, showBack: Boolean, onBack: () -> Unit, mayDial: Boolean, onCall: (Boolean) -> Unit, onDetails: () -> Unit, onFind: () -> Unit) {
    val c = talkColours
    val room = ui.room ?: return
    // Solid; TopFade follows the last of the top bars.
    Column(Modifier.fillMaxWidth()) {
        Column(Modifier.fillMaxWidth().background(c.header)) {
            Spacer(Modifier.windowInsetsTopHeight(WindowInsets.statusBars))
            Row(Modifier.fillMaxWidth().height(72.dp).padding(start = 4.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                if (showBack) {
                    IconButton(onClick = onBack, modifier = Modifier.testTag("back")) {
                        Icon(painterResource(R.drawable.ic_arrow_back), stringResource(com.danvics.hearth.shared.R.string.back), tint = c.text)
                    }
                } else Spacer(Modifier.width(12.dp))
                // The photo and name open the chat's details: a tap, and the
                // same action for accessibility, without merging the name's
                // and presence's own semantics into one node (clickable would).
                val detailsLabel = stringResource(R.string.chat_details)
                Row(
                    Modifier.weight(1f)
                        .pointerInput(onDetails) { detectTapGestures { onDetails() } }
                        .semantics { onClick(detailsLabel) { onDetails(); true } }
                        .testTag("header-details"),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                Avatar(room.name, 44.dp, pictureKey(room), { pictures.of(room) })
                Column(Modifier.weight(1f).padding(start = 14.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            room.name, fontSize = 18.sp, fontWeight = FontWeight.Medium, color = c.text, maxLines = 1,
                            overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false),
                        )
                        if (room.standard) {
                            Spacer(Modifier.width(6.dp))
                            com.danvics.hearth.talk.ui.StandardMark(modifier = Modifier.testTag("standard-mark"))
                        }
                    }
                    presenceText(ui.presence)?.let {
                        Text(it, fontSize = 13.5.sp, fontWeight = FontWeight.Medium, color = c.accent, maxLines = 1, modifier = Modifier.testTag("presence"))
                    }
                }
                }
                IconButton(onClick = onFind, modifier = Modifier.testTag("find")) {
                    Icon(painterResource(R.drawable.ic_search), stringResource(R.string.find_in_chat), tint = c.text)
                }
                if (room.kind != RoomKind.Own) {
                    IconButton(onClick = { onCall(true) }, modifier = Modifier.testTag("video-call")) {
                        Icon(painterResource(R.drawable.ic_video), stringResource(R.string.video_call), tint = if (mayDial) c.text else c.muted.copy(alpha = 0.5f))
                    }
                    IconButton(onClick = { onCall(false) }, modifier = Modifier.testTag("voice-call")) {
                        Icon(painterResource(R.drawable.ic_call), stringResource(R.string.voice_call), tint = if (mayDial) c.text else c.muted.copy(alpha = 0.5f))
                    }
                }
            }
        }
    }
}

/** Under the bars at the top (the header, and the pinned bar when there is
 *  one): a short fade, so the column slips under them softly (the mockups'
 *  mask) rather than showing through, with no gap between the two bars. */
@Composable
private fun TopFade() {
    val c = talkColours
    Box(Modifier.fillMaxWidth().height(24.dp).background(androidx.compose.ui.graphics.Brush.verticalGradient(listOf(c.header, c.header.copy(alpha = 0f)))))
}

@Composable
private fun presenceText(p: Presence): String? = when (p) {
    Presence.None -> null
    Presence.Online -> stringResource(R.string.online)
    is Presence.Typing -> if (p.names.size == 1) stringResource(R.string.typing) else p.names.joinToString(", ") + " " + stringResource(R.string.typing)
    is Presence.Members -> pluralStringResource(R.plurals.members, p.count, p.count)
}

/** The message being answered, above the bar, with its close button. */
@Composable
private fun ReplyBar(m: Message, onCancel: () -> Unit) {
    val c = talkColours
    Row(
        Modifier.padding(horizontal = 12.dp).padding(bottom = 6.dp).fillMaxWidth().shadow(2.dp, RoundedCornerShape(20.dp))
            .background(c.high, RoundedCornerShape(20.dp)).padding(start = 12.dp, top = 8.dp, bottom = 8.dp).testTag("reply-bar"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.width(3.dp).height(36.dp).background(c.accent, RoundedCornerShape(3.dp)))
        Column(Modifier.weight(1f).padding(start = 10.dp)) {
            Text(m.senderName, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, color = c.accent, maxLines = 1)
            Text(
                (m.body as? Body.Text)?.text?.let(::plainText) ?: (m.body as? Body.Photo)?.caption?.ifEmpty { stringResource(R.string.photo) } ?: stringResource(R.string.message),
                fontSize = 14.sp, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
        }
        IconButton(onClick = onCancel, modifier = Modifier.testTag("reply-cancel")) {
            Icon(painterResource(R.drawable.ic_close), stringResource(R.string.cancel_reply), tint = c.muted)
        }
    }
}

/** A held message's sheet offers this many of its links. */
private const val SHEET_LINKS = 3

/**
 * A long press's sheet: the quick reactions, then the message's links
 * (each as the bubble draws it, with Open, Copy and Share), Reply, Reply
 * in thread, Copy, Edit (one's own words), Pin or Unpin, Forward, Select,
 * and the deletions. A message still sending has only what needs no
 * number. The sheet scrolls when it is taller than the screen.
 */
@Composable
private fun ActionsSheet(
    m: Message, links: List<Link>, onOpenLink: (Link) -> Unit, onCopyLink: (Link) -> Unit, onShareLink: (Link) -> Unit,
    inThread: Boolean, onReact: (String) -> Unit, onReply: () -> Unit, onThread: () -> Unit, onCopy: () -> Unit,
    onEdit: () -> Unit, onPin: () -> Unit, onForward: () -> Unit, onSelect: () -> Unit, onDelete: () -> Unit,
    onDraft: (() -> Unit)? = null,
    onTranscribe: (() -> Unit)? = null,
) {
    val c = talkColours
    Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(bottom = 16.dp).testTag("actions")) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp), horizontalArrangement = Arrangement.SpaceBetween) {
            for (e in QuickReactions) {
                val mine = m.reactions.any { it.mine && it.emoji == e }
                Box(
                    Modifier.size(48.dp).clip(CircleShape).background(if (mine) c.soft else c.high).clickable { onReact(e) }.testTag("react:$e"),
                    contentAlignment = Alignment.Center,
                ) { Text(e, fontSize = 24.sp) }
            }
        }
        Spacer(Modifier.height(8.dp))
        links.take(SHEET_LINKS).forEachIndexed { i, link ->
            Text(
                link.shown, fontSize = 13.sp, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis,
                modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp).testTag("link-shown:$i"),
            )
            SheetRow(R.drawable.ic_open, R.string.open_link, "action-link-open:$i") { onOpenLink(link) }
            SheetRow(R.drawable.ic_link, R.string.copy_link, "action-link-copy:$i") { onCopyLink(link) }
            SheetRow(R.drawable.ic_share, R.string.share_link, "action-link-share:$i") { onShareLink(link) }
        }
        val numbered = m.seq > 0 && m.body !is Body.Deleted
        if (!inThread) SheetRow(R.drawable.ic_reply, R.string.reply, "action-reply", onClick = onReply)
        if (!inThread && numbered && m.body !is Body.Notice && m.body !is Body.Call) {
            SheetRow(R.drawable.ic_thread, R.string.reply_in_thread, "action-thread", onClick = onThread)
        }
        if (!inThread && onDraft != null) SheetRow(R.drawable.ic_compose, R.string.draft_reply, "action-draft", onClick = onDraft)
        if (onTranscribe != null) SheetRow(R.drawable.ic_text_words, R.string.transcribe, "action-transcribe", onClick = onTranscribe)
        if (m.body is Body.Text) SheetRow(R.drawable.ic_copy, R.string.copy, "action-copy", onClick = onCopy)
        if (!inThread && numbered && m.own && m.body is Body.Text) SheetRow(R.drawable.ic_edit, R.string.edit, "action-edit", onClick = onEdit)
        if (!inThread && numbered) {
            SheetRow(if (m.pinned) R.drawable.ic_pin_off else R.drawable.ic_pin, if (m.pinned) R.string.unpin else R.string.pin, "action-pin", onClick = onPin)
        }
        SheetRow(R.drawable.ic_forward, R.string.forward, "action-forward", onClick = onForward)
        if (!inThread) SheetRow(R.drawable.ic_select, R.string.select, "action-select", onClick = onSelect)
        SheetRow(R.drawable.ic_delete, R.string.delete, "action-delete", danger = true, onClick = onDelete)
    }
}

/**
 * Every delete's one question (messages, the chosen ones, a chat): for
 * everyone, where that may be ([everyone]), or for me. [onDelete] is told
 * which.
 */
@Composable
fun DeleteDialog(title: String, everyone: Boolean, onDismiss: () -> Unit, onDelete: (Boolean) -> Unit) {
    val danger = MaterialTheme.colorScheme.error
    androidx.compose.material3.AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        // One below the other: the words do not fit side by side.
        confirmButton = {
            Column(horizontalAlignment = Alignment.End) {
                if (everyone) {
                    androidx.compose.material3.TextButton(onClick = { onDelete(true) }, modifier = Modifier.testTag("delete-everyone")) {
                        Text(stringResource(R.string.delete_for_everyone), color = danger)
                    }
                }
                androidx.compose.material3.TextButton(onClick = { onDelete(false) }, modifier = Modifier.testTag("delete-me")) {
                    Text(stringResource(R.string.delete_for_me), color = danger)
                }
                androidx.compose.material3.TextButton(onClick = onDismiss, modifier = Modifier.testTag("delete-cancel")) {
                    Text(stringResource(R.string.cancel))
                }
            }
        },
    )
}

/** One 52 dp row of a sheet (docs/design.md, Sheets). */
@Composable
fun SheetRow(icon: Int, label: Int, tag: String, danger: Boolean = false, onClick: () -> Unit) {
    val colour = if (danger) MaterialTheme.colorScheme.error else talkColours.text
    Row(
        Modifier.fillMaxWidth().heightIn(min = 52.dp).clickable(onClick = onClick).padding(horizontal = 16.dp).testTag(tag),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(painterResource(icon), null, tint = if (danger) colour else talkColours.muted)
        Spacer(Modifier.width(16.dp))
        Text(stringResource(label), style = MaterialTheme.typography.bodyLarge, color = colour)
    }
}

/** Forward: the chats to send it to. */
@Composable
private fun ForwardSheet(rooms: List<Room>, pictures: Pictures, onPick: (Room) -> Unit) {
    val c = talkColours
    LazyColumn(Modifier.fillMaxWidth().testTag("forward")) {
        item { Text(stringResource(R.string.forward), style = MaterialTheme.typography.titleMedium, color = c.text, modifier = Modifier.padding(16.dp)) }
        items(rooms, key = { it.id }) { r ->
            Row(
                Modifier.fillMaxWidth().clickable { onPick(r) }.padding(horizontal = 16.dp, vertical = 8.dp).testTag("forward:${r.name}"),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Avatar(r.name, 40.dp, pictureKey(r), { pictures.of(r) })
                Spacer(Modifier.width(16.dp))
                Text(r.name, style = MaterialTheme.typography.bodyLarge, color = c.text)
            }
        }
    }
}

/** A photo, sticker or comic full screen; a tap anywhere closes it. */
@Composable
private fun Viewer(m: Message, actions: BubbleActions, onClose: () -> Unit) {
    Box(
        Modifier.fillMaxSize().background(Color.Black).clickable(onClick = onClose).statusBarsPadding().testTag("viewer"),
        contentAlignment = Alignment.Center,
    ) {
        val side = androidx.compose.ui.platform.LocalConfiguration.current.screenWidthDp.dp
        FilePicture(
            "full-${m.key}", side, Modifier.fillMaxWidth().height(side * 1.4f),
            { actions.picture(m) }, contentScale = androidx.compose.ui.layout.ContentScale.Fit,
            // Opened from Chat details before the chat had drawn it.
            onUndrawn = {
                if (m.body is Body.Photo) {
                    com.danvics.hearth.talk.ui.Pictures.undrawn[m.key] = Unit
                    onClose()
                    actions.onOpen(m)
                }
            },
        )
    }
}
