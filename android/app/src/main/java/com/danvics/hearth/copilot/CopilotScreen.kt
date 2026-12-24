@file:OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class, androidx.compose.material3.ExperimentalMaterial3Api::class)

package com.danvics.hearth.copilot

import android.content.ClipData
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconToggleButton
import androidx.compose.material3.InputChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isAltPressed
import androidx.compose.ui.input.key.isCtrlPressed
import androidx.compose.ui.input.key.isShiftPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.ClipEntry
import androidx.compose.ui.platform.LocalClipboard
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.content.FileProvider
import com.danvics.hearth.R
import com.danvics.hearth.app.Timings
import com.danvics.hearth.core.CopilotPart
import com.danvics.hearth.core.CopilotSteps
import com.danvics.hearth.core.FileEntry
import com.danvics.hearth.files.TestSeams
import com.danvics.hearth.platform.rememberCameraShot
import com.danvics.hearth.ui.HearthTopBar
import com.danvics.hearth.ui.hearthColours
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * The Copilot (plan section 7): its chats and the chat open. Phones show
 * one at a time (the chat first; its bar's Chats button shows the list);
 * tablets show the list beside the chat. [onLink] opens a Hearth link in
 * the app (a source, Show in Files); [pickFile] asks for a file of Files
 * (to attach, or for a project). A turn is CopilotTurn.kt, the history
 * CopilotHistory.kt, the cards CopilotCards.kt.
 */
@Composable
fun CopilotPlace(
    model: CopilotModel,
    wide: Boolean,
    onBack: (() -> Unit)?,
    onLink: (String) -> Unit,
    pickFile: (onPick: (FileEntry) -> Unit) -> Unit,
) {
    // Phones: the list shown over the chat.
    var listing by rememberSaveable { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val aloud = remember(model) { CopilotAloud(model.core, scope, model::failed) }
    DisposableEffect(aloud) { onDispose { aloud.stop() } }
    // Leaving the app: a deletion still offered for Undo is done.
    val lifecycle = androidx.lifecycle.compose.LocalLifecycleOwner.current
    DisposableEffect(lifecycle, model) {
        val o = androidx.lifecycle.LifecycleEventObserver { _, e -> if (e == androidx.lifecycle.Lifecycle.Event.ON_STOP) model.deletePending() }
        lifecycle.lifecycle.addObserver(o)
        onDispose { lifecycle.lifecycle.removeObserver(o) }
    }
    val snackbar = remember { SnackbarHostState() }
    val offlineWord = stringResource(R.string.offline)
    val savedWord = stringResource(R.string.copilot_saved, "%s")
    val deletedWord = stringResource(R.string.copilot_deleted, "%s")
    val show = stringResource(R.string.copilot_show)
    val undo = stringResource(R.string.copilot_undo)
    // A retry can only retire the matching read failure. Uploads,
    // refused sends and read-aloud errors remain in the snackbar queue.
    LaunchedEffect(model) {
        val reads = mutableMapOf<CopilotModel.Read, Job>()
        model.notice.collect { notice ->
            when (notice) {
                is CopilotModel.Notice.Failure -> {
                    val shown = launch { snackbar.showSnackbar(notice.words.ifEmpty { offlineWord }) }
                    notice.read?.let { reads.put(it, shown)?.cancel() }
                }
                is CopilotModel.Notice.Settled -> reads.remove(notice.read)?.cancel()
            }
        }
    }
    LaunchedEffect(model) {
        model.banner.collect { b ->
            scope.launch {
                val r = snackbar.showSnackbar(
                    message = (if (b.undo != null) deletedWord else savedWord).replace("%s", b.name),
                    actionLabel = if (b.undo != null) undo else show,
                    duration = SnackbarDuration.Short,
                )
                if (r == SnackbarResult.ActionPerformed) {
                    b.undo?.let(model::undoDelete)
                    b.link?.let(onLink)
                }
            }
        }
    }
    LaunchedEffect(model) { if (model.chat == null) model.newChat() }
    Box(Modifier.fillMaxSize()) {
        if (wide) {
            Row(Modifier.fillMaxSize()) {
                Box(Modifier.width(300.dp).fillMaxHeight()) {
                    ChatList(model, onBack = onBack, onOpen = { if (it != 0L) model.open(it) }, pickFile = pickFile)
                }
                VerticalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                Box(Modifier.weight(1f).fillMaxHeight()) { Chat(model, aloud, wide = true, onBack = null, onList = null, onLink, pickFile) }
            }
        } else if (listing) {
            BackHandler { listing = false }
            ChatList(model, onBack = { listing = false }, onOpen = { if (it != 0L) model.open(it); listing = false }, pickFile = pickFile)
        } else {
            if (onBack != null) BackHandler(onBack = onBack)
            Chat(model, aloud, wide = false, onBack = onBack, onList = { Timings.start(CopilotModel.LIST_SPAN); model.reload(); listing = true }, onLink, pickFile)
        }
        SnackbarHost(snackbar, Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(bottom = 96.dp).testTag("copilot-banner"))
    }
}

/** A retry stays with the list or chat it reads, above the cached data. */
@Composable
internal fun CopilotOffline(tag: String, retry: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 16.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Icon(painterResource(R.drawable.ic_offline), null, Modifier.size(20.dp))
        Text(stringResource(R.string.offline), Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium)
        TextButton(onClick = retry, modifier = Modifier.testTag(tag)) { Text(stringResource(R.string.retry)) }
    }
}

/** The chat open: its turns, the answer drawn as it streams, the field. */
@Composable
private fun Chat(
    model: CopilotModel,
    aloud: CopilotAloud,
    wide: Boolean,
    onBack: (() -> Unit)?,
    onList: (() -> Unit)?,
    onLink: (String) -> Unit,
    pickFile: (onPick: (FileEntry) -> Unit) -> Unit,
) {
    val list = rememberLazyListState()
    val scope = rememberCoroutineScope()
    val clipboard = LocalClipboard.current
    val field = remember { FocusRequester() }
    var shortcuts by remember { mutableStateOf(false) }
    val turns = model.turns
    val last = turns.lastOrNull()
    // The newest words stay in view as they arrive only while the person is
    // at the end (ChatFollow: the web's rule and threshold): any move up by
    // their hand stops it until they come back near the end or tap Jump to
    // latest (Maintainer, 2026-12-07 and 2026-12-13: the answer kept pulling
    // him down while he read above). The list is keyed by turn, so what
    // grows above the turn in view never moves it.
    var follows by remember { mutableStateOf(true) }
    val rule = remember { ChatFollow() }
    // The person's finger is on the chat or its fling runs: nothing is
    // scrolled for them meanwhile (a word's scroll to the end stopped the
    // fling).
    var dragging by remember { mutableStateOf(false) }
    var flinging by remember { mutableStateOf(false) }
    val near = with(androidx.compose.ui.platform.LocalDensity.current) { ChatFollow.NEAR_DP.dp.toPx() }
    LaunchedEffect(list) {
        list.interactionSource.interactions.collect { i ->
            when (i) {
                is androidx.compose.foundation.interaction.DragInteraction.Start -> dragging = true
                is androidx.compose.foundation.interaction.DragInteraction.Stop,
                is androidx.compose.foundation.interaction.DragInteraction.Cancel -> dragging = false
                else -> Unit
            }
        }
    }
    // Only flings come through here (the drag is its interaction above).
    val flings = remember(list) {
        object : androidx.compose.ui.input.nestedscroll.NestedScrollConnection {
            override suspend fun onPreFling(available: androidx.compose.ui.unit.Velocity): androidx.compose.ui.unit.Velocity {
                flinging = true
                return androidx.compose.ui.unit.Velocity.Zero
            }

            override suspend fun onPostFling(
                consumed: androidx.compose.ui.unit.Velocity,
                available: androidx.compose.ui.unit.Velocity,
            ): androidx.compose.ui.unit.Velocity {
                flinging = false
                return androidx.compose.ui.unit.Velocity.Zero
            }
        }
    }
    // After each layout, as the web's scroll handler: the rule reads where
    // the list is now.
    LaunchedEffect(list) {
        snapshotFlow { Triple(list.place, list.layoutInfo.below(), list.layoutInfo.viewportSize.height) }
            .collect { (now, below, tall) ->
                val had = follows
                follows = rule.follows(follows, now, below, near, tall)
                // TEMPORARY (copilot-top).
                if (had != follows) android.util.Log.i("hearth.follow", "follows $had to $follows at=${now.index}/${now.offset} below=$below tall=$tall writing=${model.writing}")
            }
    }
    // To the end in a task of its own: a drag that starts meanwhile
    // cancels the scroll, not the watch below.
    val end = rememberChatEnd(list, turns.size)
    // TEMPORARY (copilot-top): each scroll to the end, and whether a turn
    // the list does not hold yet was there (what sent the chat to its top).
    val composed = rememberUpdatedState(turns.size)
    val toEnd = {
        scope.launch {
            val want = model.turns.size
            val held = composed.value
            val from = list.place
            end()
            android.util.Log.i(
                "hearth.follow",
                "toEnd model=$want held=$held ${if (want > held) "TURN-NOT-HELD-YET" else "ok"} laid=${list.layoutInfo.totalItemsCount} " +
                    "from=${from.index}/${from.offset} to=${list.place.index}/${list.place.offset} below=${list.layoutInfo.below()} " +
                    "follows=$follows writing=${model.writing}",
            )
        }
    }
    // While it follows, whatever grew (words, a table or picture drawn, a
    // step opened, the keyboard, a finished turn's actions row) is
    // scrolled to, after its layout, as the web's resize observer does.
    LaunchedEffect(list) {
        snapshotFlow {
            val i = list.layoutInfo
            val still = follows && !dragging && !flinging
            listOf(i.totalItemsCount, i.visibleItemsInfo.lastOrNull()?.size ?: 0, i.viewportSize.height, if (still) 1 else 0)
        }.collect { if (follows && !dragging && !flinging && list.layoutInfo.below() > 1f) toEnd() }
    }
    // A new answer (a question sent, Answer again, Continue, a proposal
    // decided) and another chat opened: to the end once, following.
    LaunchedEffect(model.writing) {
        if (model.writing) {
            follows = true
            toEnd()
        }
    }
    LaunchedEffect(model.chat) {
        follows = true
        toEnd()
    }
    // The keyboard's shortcuts (the web's keys.ts), on a hardware keyboard.
    val keys = Modifier.onPreviewKeyEvent { e ->
        if (e.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
        when {
            e.key == Key.Escape && e.isShiftPressed -> { field.requestFocus(); true }
            e.key == Key.Escape && model.writing -> { model.stop(); true }
            e.isAltPressed && e.key == Key.N -> { model.newChat(); true }
            e.isAltPressed && e.key == Key.R -> { last?.let { if (!model.writing) model.again(it.key) }; true }
            e.isAltPressed && e.key == Key.C -> {
                val answers = last?.parts?.filterIsInstance<CopilotPart.Answer>().orEmpty()
                if (answers.isNotEmpty()) {
                    val text = model.copyText(answers.joinToString("\n\n") { it.text }, answers.flatMap { it.cited })
                    scope.launch { clipboard.setClipEntry(ClipEntry(ClipData.newPlainText("", text))) }
                }
                true
            }
            e.isCtrlPressed && e.key == Key.Slash -> { shortcuts = true; true }
            else -> false
        }
    }
    Column(Modifier.fillMaxSize().statusBarsPadding().imePadding().then(keys)) {
        HearthTopBar(model.title.ifEmpty { stringResource(R.string.copilot) }, onBack = onBack, backTag = "copilot-back") {
            if (onList != null) {
                IconButton(onClick = onList, modifier = Modifier.testTag("copilot-list")) {
                    Icon(painterResource(R.drawable.ic_history), stringResource(R.string.copilot_chats))
                }
            }
            if (wide) {
                IconButton(onClick = { shortcuts = true }, modifier = Modifier.testTag("copilot-shortcuts")) {
                    Icon(painterResource(R.drawable.ic_keyboard), stringResource(R.string.copilot_shortcuts))
                }
            }
            IconButton(onClick = { model.newChat() }, modifier = Modifier.testTag("copilot-new-chat")) {
                Icon(painterResource(R.drawable.ic_compose), stringResource(R.string.copilot_new_chat))
            }
        }
        val current = model.chat
        if (model.threadOffline && current != null && !model.writing) {
            CopilotOffline("copilot-retry-chat") { model.retryThread(current) }
        } else if (!wide && model.historyOffline && current == 0L && !model.writing) {
            CopilotOffline("copilot-retry-history", model::refresh)
        }
        Box(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.TopCenter) {
            LazyColumn(
                Modifier.widthIn(max = 760.dp).fillMaxSize().nestedScroll(flings).testTag("copilot-turns"),
                state = list,
                contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 16.dp, vertical = 8.dp),
                verticalArrangement = Arrangement.spacedBy(20.dp),
            ) {
                item(key = "older") {
                    if (model.more) {
                        TextButton(onClick = model::older, modifier = Modifier.fillMaxWidth()) { Text(stringResource(R.string.copilot_more)) }
                    }
                }
                items(turns, key = { it.key }) { t -> TurnView(model, aloud, t, isLast = t === last, onLink = onLink) }
            }
        }
        // While an answer is written and the chat does not follow: back to
        // its end, following again (the web's: shown while away and live).
        if (!follows && model.writing) {
            Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                FilledTonalButton(
                    onClick = {
                        follows = true
                        toEnd()
                    },
                    modifier = Modifier.testTag("copilot-jump"),
                ) { Text(stringResource(R.string.copilot_jump)) }
            }
        }
        Composer(model, field, pickFile)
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
    if (shortcuts) Shortcuts { shortcuts = false }
}

/** The shortcuts listed (the web's Shortcuts.tsx). */
@Composable
private fun Shortcuts(onDismiss: () -> Unit) {
    val keys = listOf(
        "Enter" to R.string.copilot_send,
        "Shift+Enter" to R.string.copilot_key_new_line,
        "Esc" to R.string.copilot_key_stop,
        "↑" to R.string.copilot_key_edit_last,
        "Shift+Esc" to R.string.copilot_key_field,
        "Alt+N" to R.string.copilot_new_chat,
        "Alt+R" to R.string.copilot_again,
        "Alt+C" to R.string.copilot_key_copy_last,
        "Ctrl+/" to R.string.copilot_shortcuts,
    )
    androidx.compose.material3.AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.copilot_shortcuts)) },
        text = {
            Column(Modifier.testTag("copilot-shortcuts-list")) {
                keys.forEach { (k, w) ->
                    Row(Modifier.fillMaxWidth().padding(vertical = 4.dp)) {
                        Text(stringResource(w), Modifier.weight(1f))
                        Text(k, style = MaterialTheme.typography.labelLarge)
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.close)) } },
    )
}

/** The field: what the next question carries (files, a branch, a queued
 *  question), Attach (Files, photos, the camera, the device's files), the
 *  model, Make pictures, Send (Stop while it writes). */
@Composable
private fun Composer(model: CopilotModel, field: FocusRequester, pickFile: (onPick: (FileEntry) -> Unit) -> Unit) {
    var text by rememberSaveable { mutableStateOf("") }
    // Restore into an empty field. If the person has already typed
    // something else, leave the unsent question on its own chip.
    LaunchedEffect(model.returned) {
        if (text.isEmpty()) text = model.recover(text)
    }
    var models by remember { mutableStateOf(false) }
    var attach by remember { mutableStateOf(false) }
    val context = androidx.compose.ui.platform.LocalContext.current
    val scope = rememberCoroutineScope()
    val photoWord = stringResource(R.string.copilot_photo, "%s")
    val unreadable = stringResource(R.string.copilot_attach_unreadable)
    // A file of the device: copied into the app's cache (its permission
    // ends with the picker's), then uploaded.
    var pickingFor by rememberSaveable { mutableStateOf<Int?>(null) }
    val take: (android.net.Uri) -> Unit = take@{ uri ->
        val target = pickingFor
        if (model.composer != target) return@take
        scope.launch {
            // If navigation cancels the copy while the device is reading,
            // this scope still owns the file until upload takes it.
            var pending: DevicePick.Picked? = null
            try {
                withContext(Dispatchers.IO) {
                    pending = try {
                        DevicePick.copy(context, uri, photoWord)
                    } catch (_: java.io.IOException) {
                        null
                    } catch (_: SecurityException) {
                        null
                    } catch (_: IllegalArgumentException) {
                        null
                    }
                }
                if (model.composer != target) return@launch
                val picked = pending
                if (picked == null) model.failed(unreadable) else {
                    model.upload(picked.file, picked.name, picked.mime)
                    pending = null
                }
            } finally {
                pending?.file?.delete()
            }
        }
    }
    val photos = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(10)) { it.forEach(take) }
    val documents = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { it.forEach(take) }
    // The system's camera writes into a file of the app's cache, kept
    // through the activity being recreated behind it; the photo goes up
    // as a picked one does, under the time it was taken.
    var shot by rememberCameraShot()
    val taken: (Boolean) -> Unit = taken@{ ok ->
        val f = shot ?: return@taken
        shot = null
        if (ok && pickingFor == model.composer && f.length() > 0) model.upload(f, DevicePick.takenName(photoWord, java.time.LocalDateTime.now()), "image/jpeg") else f.delete()
    }
    val camera = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture(), taken)
    val hasCamera = remember {
        context.packageManager.hasSystemFeature(android.content.pm.PackageManager.FEATURE_CAMERA_ANY) || TestSeams.takePhoto != null
    }
    fun takePhoto() {
        pickingFor = model.composer
        val dir = java.io.File(context.cacheDir, "camera").apply { mkdirs() }
        val f = java.io.File(dir, "copilot-${System.nanoTime()}.jpg").also { shot = it }
        val seam = TestSeams.takePhoto
        if (seam != null) taken(seam(f)) else camera.launch(FileProvider.getUriForFile(context, context.packageName + ".camera", f))
    }
    // Sent: the keyboard goes and the field lets go of the focus (as on
    // iOS), so the answer has the screen to stream on and a long press in
    // it can take the focus its selection's menu needs.
    val keyboard = androidx.compose.ui.platform.LocalSoftwareKeyboardController.current
    val focus = androidx.compose.ui.platform.LocalFocusManager.current
    val send = {
        if (model.send(text)) {
            text = ""
            keyboard?.hide()
            focus.clearFocus()
        }
    }
    Column(Modifier.fillMaxWidth().navigationBarsPadding().padding(horizontal = 12.dp, vertical = 8.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Surface(Modifier.widthIn(max = 760.dp).fillMaxWidth(), shape = RoundedCornerShape(24.dp), color = hearthColours.fill) {
            Column(Modifier.padding(6.dp)) {
                FlowRow(Modifier.padding(horizontal = 8.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    if (model.branching != null) {
                        InputChip(
                            selected = false, onClick = { model.branchFrom(null) },
                            label = { Text(stringResource(R.string.copilot_branch)) },
                            leadingIcon = { Icon(painterResource(R.drawable.ic_branch), null, Modifier.size(16.dp)) },
                            trailingIcon = { Icon(painterResource(R.drawable.ic_close), stringResource(R.string.copilot_remove), Modifier.size(16.dp)) },
                            modifier = Modifier.testTag("copilot-branching"),
                        )
                    }
                    model.returned?.let { q ->
                        InputChip(
                            selected = false, onClick = { text = model.recover(text) },
                            label = {
                                Text(stringResource(R.string.copilot_unsent, q), maxLines = 1,
                                    overflow = TextOverflow.Ellipsis, modifier = Modifier.widthIn(max = 220.dp))
                            },
                            leadingIcon = { Icon(painterResource(R.drawable.ic_edit), null, Modifier.size(16.dp)) },
                            modifier = Modifier.testTag("copilot-unsent"),
                        )
                    }
                    model.queued?.let { q ->
                        InputChip(
                            selected = false, onClick = model::unqueue,
                            label = { Text(q, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.widthIn(max = 220.dp)) },
                            leadingIcon = { Icon(painterResource(R.drawable.ic_clock), null, Modifier.size(16.dp)) },
                            trailingIcon = { Icon(painterResource(R.drawable.ic_close), stringResource(R.string.copilot_remove), Modifier.size(16.dp)) },
                            modifier = Modifier.testTag("copilot-queued"),
                        )
                    }
                    model.attached.forEach { a ->
                        InputChip(
                            selected = false, onClick = { model.unattach(a) },
                            label = { Text(a.name, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.widthIn(max = 180.dp)) },
                            leadingIcon = if (a.kind == "picture") ({ Icon(painterResource(R.drawable.ic_image), null, Modifier.size(16.dp)) }) else null,
                            trailingIcon = { Icon(painterResource(R.drawable.ic_close), stringResource(R.string.close), Modifier.size(16.dp)) },
                            modifier = Modifier.testTag("copilot-attached:${a.name}"),
                        )
                    }
                    model.uploading.forEach { name ->
                        Row(Modifier.padding(vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                            CircularProgressIndicator(Modifier.size(16.dp), strokeWidth = 2.dp)
                            Text(name, Modifier.padding(start = 6.dp), maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodySmall)
                        }
                    }
                }
                if (model.blind) {
                    Text(stringResource(R.string.copilot_blind, model.effectiveModel), color = MaterialTheme.colorScheme.error,
                        style = MaterialTheme.typography.bodySmall, modifier = Modifier.padding(horizontal = 12.dp).testTag("copilot-blind"))
                }
                TextField(
                    text, { text = it },
                    placeholder = { Text(stringResource(R.string.copilot_ask)) },
                    modifier = Modifier.fillMaxWidth().focusRequester(field).testTag("copilot-field").onPreviewKeyEvent { e ->
                        // A hardware keyboard's Enter sends, Shift+Enter is a
                        // new line; the phone's own keyboard makes new lines
                        // (the web's). The Up arrow in an empty field edits
                        // the last question.
                        val hardware = e.nativeKeyEvent.device?.isVirtual == false
                        when {
                            !hardware || e.type != KeyEventType.KeyDown -> false
                            e.key == Key.Enter && !e.isShiftPressed -> { send(); true }
                            e.key == Key.DirectionUp && text.isEmpty() -> { model.editLast(); true }
                            else -> false
                        }
                    },
                    maxLines = 6,
                    colors = TextFieldDefaults.colors(
                        focusedContainerColor = Color.Transparent, unfocusedContainerColor = Color.Transparent,
                        focusedIndicatorColor = Color.Transparent, unfocusedIndicatorColor = Color.Transparent,
                    ),
                )
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Box {
                        IconButton(onClick = { attach = true }, modifier = Modifier.testTag("copilot-attach")) {
                            Icon(painterResource(R.drawable.ic_attach), stringResource(R.string.copilot_attach))
                        }
                        DropdownMenu(attach, onDismissRequest = { attach = false }) {
                            DropdownMenuItem(text = { Text(stringResource(R.string.copilot_attach_files)) },
                                leadingIcon = { Icon(painterResource(R.drawable.ic_app_files), null) },
                                onClick = {
                                    attach = false
                                    val target = model.composer
                                    pickFile { if (model.composer == target) model.attach(it.id) }
                                }, modifier = Modifier.testTag("copilot-attach-files"))
                            DropdownMenuItem(text = { Text(stringResource(R.string.copilot_attach_photos)) },
                                leadingIcon = { Icon(painterResource(R.drawable.ic_image), null) },
                                onClick = {
                                    attach = false
                                    pickingFor = model.composer
                                    photos.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
                                }, modifier = Modifier.testTag("copilot-attach-photos"))
                            if (hasCamera) {
                                DropdownMenuItem(text = { Text(stringResource(R.string.take_photo)) },
                                    leadingIcon = { Icon(painterResource(R.drawable.ic_camera), null) },
                                    onClick = { attach = false; takePhoto() }, modifier = Modifier.testTag("copilot-attach-camera"))
                            }
                            DropdownMenuItem(text = { Text(stringResource(R.string.copilot_attach_device)) },
                                leadingIcon = { Icon(painterResource(R.drawable.ic_upload), null) },
                                onClick = {
                                    attach = false
                                    pickingFor = model.composer
                                    documents.launch(arrayOf("*/*"))
                                }, modifier = Modifier.testTag("copilot-attach-device"))
                        }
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
                                        leadingIcon = if (m.vision) ({ Icon(painterResource(R.drawable.ic_eye), stringResource(R.string.copilot_sees_pictures)) }) else null,
                                        trailingIcon = if (m.name == model.effectiveModel) ({ Icon(painterResource(R.drawable.ic_check), null) }) else null,
                                        onClick = { model.model = m.name; models = false },
                                    )
                                }
                            }
                        }
                    }
                    if (model.prefs.images) {
                        val on = model.pictures ?: model.prefs.pictures
                        IconToggleButton(on, { model.pictures = it }, modifier = Modifier.testTag("copilot-pictures")) {
                            Icon(painterResource(R.drawable.ic_image), stringResource(R.string.copilot_pictures),
                                tint = if (on) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                    }
                    Spacer(Modifier.weight(1f))
                    if (model.writing) {
                        if (text.isNotBlank() && model.queued == null) {
                            IconButton(onClick = send, enabled = model.canSend(text), modifier = Modifier.testTag("copilot-queue")) {
                                Icon(painterResource(R.drawable.ic_send), stringResource(R.string.copilot_send))
                            }
                        }
                        FilledIconButton(onClick = model::stop, modifier = Modifier.testTag("copilot-stop")) {
                            Icon(painterResource(R.drawable.ic_stop_filled), stringResource(R.string.copilot_stop))
                        }
                    } else {
                        FilledIconButton(
                            onClick = send,
                            enabled = model.canSend(text),
                            modifier = Modifier.testTag("copilot-send"),
                        ) { Icon(painterResource(R.drawable.ic_send), stringResource(R.string.copilot_send)) }
                    }
                }
            }
        }
    }
}

/** A file the person picked on the device, copied for its upload. */
internal object DevicePick {
    /** What was copied: the copy, its name and type. */
    data class Picked(val file: java.io.File, val name: String, val mime: String)

    /** A photo just taken's name: [photo] ("Photo %s") with the time it was
     *  taken to the second, so several taken in a day keep names of their
     *  own (the iPhone's camera names them the same way). */
    fun takenName(photo: String, at: java.time.LocalDateTime): String =
        photo.replace("%s", at.format(TAKEN)) + ".jpg"

    private val TAKEN = java.time.format.DateTimeFormatter.ofPattern("yyyy-MM-dd HH.mm.ss")

    /** Copies [uri]'s bytes into the cache; a picture without a name of its
     *  own (the photo picker's) is called [photo] with the date. */
    fun copy(context: android.content.Context, uri: android.net.Uri, photo: String): Picked? {
        val resolver = context.contentResolver
        val mime = resolver.getType(uri).orEmpty()
        var name = resolver.query(uri, arrayOf(android.provider.OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
            if (c.moveToFirst()) c.getString(0) else null
        }.orEmpty()
        if (name.isEmpty()) {
            val ext = android.webkit.MimeTypeMap.getSingleton().getExtensionFromMimeType(mime) ?: "jpg"
            name = photo.replace("%s", java.time.LocalDate.now().toString()) + ".$ext"
        }
        val dir = java.io.File(context.cacheDir, "copilot-uploads").apply { mkdirs() }
        val copy = java.io.File.createTempFile("pick", null, dir)
        var kept = false
        try {
            val source = resolver.openInputStream(uri) ?: return null
            source.use { i -> copy.outputStream().use { o -> i.copyTo(o) } }
            kept = true
            return Picked(copy, name, mime)
        } finally {
            if (!kept) copy.delete()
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

/**
 * Scrolls [list] to the chat's very end, the foot of its item [last] (a
 * long answer is taller than the screen, and its newest words are at its
 * foot), in one step: an offset past the end is held at it. Two steps (the
 * turn's top, then its foot) showed a move up between them, which stopped
 * the following.
 *
 * [last] is the one of the composition that filled the list, never the
 * model's own count read as it scrolls: a turn added since the last frame
 * is not in the list yet, and a list asked for an item past its end goes
 * to the TOP of its last one. That was the top of the turn before, a move
 * up, so the chat stopped following and the question just asked stayed out
 * of sight. The new turn is scrolled to once it is laid out (the watch on
 * the list's size, in Chat).
 */
@Composable
internal fun rememberChatEnd(list: LazyListState, last: Int): suspend () -> Unit {
    val held by rememberUpdatedState(last)
    return remember(list) { suspend { list.scrollToItem(held, Int.MAX_VALUE / 2) } }
}
