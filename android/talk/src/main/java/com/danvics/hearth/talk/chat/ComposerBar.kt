package com.danvics.hearth.talk.chat

import android.Manifest
import android.content.pm.PackageManager
import android.view.ActionMode
import android.view.Menu
import android.view.MenuItem
import android.view.View
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalTextToolbar
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.TextToolbar
import androidx.compose.ui.platform.TextToolbarStatus
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.model.LinkPreviewDraft
import com.danvics.hearth.talk.platform.VoiceNote
import com.danvics.hearth.talk.platform.VoiceRecorder
import com.danvics.hearth.talk.ui.talkColours
import kotlinx.coroutines.delay

/**
 * The chat's one floating bar: attach, the field (the sticker button and
 * the camera at its end) and the microphone that becomes Send while there
 * is text. Selected words offer
 * Format in the selection's menu (Bold, Italic, Strikethrough, Monospace,
 * Link, Quote, as Telegram's Android), and formatted text pasted from
 * another app comes in as Markdown. Over the bar, the preview of the
 * draft's link. Holding the microphone records a voice note: slide left
 * to throw it away, up to lock it, after which a panel holds the clock
 * and the live waveform, Discard, pause and Send. `/xkcd` and words sent
 * opens the picker's comics.
 */
@Composable
fun ComposerBar(
    draft: String,
    onDraft: (String) -> Unit,
    onFormat: (DraftMark, Int, Int) -> Pair<String, Pair<Int, Int>>,
    onSend: () -> Unit,
    onAttach: () -> Unit,
    onCamera: () -> Unit,
    onPick: (PickerTab, String) -> Unit,
    recorder: VoiceRecorder,
    onVoice: (VoiceNote) -> Unit,
    preview: LinkPreviewDraft?,
    onDismissPreview: () -> Unit,
    onSendLater: (() -> Unit)? = null,
) {
    val c = talkColours
    var recording by remember { mutableStateOf(false) }
    var locked by remember { mutableStateOf(false) }
    var slide by remember { mutableStateOf(VoiceSlide.Holding) }
    Column(Modifier.fillMaxWidth()) {
        preview?.let { PreviewStrip(it, onDismissPreview) }
        if (locked && recording) {
            LockedPanel(recorder, onDiscard = {
                recorder.cancel(); recording = false; locked = false
            }, onSend = {
                recorder.stop()?.let(onVoice); recording = false; locked = false
            })
        } else {
            Row(
                Modifier.padding(start = 12.dp, end = 12.dp, bottom = 12.dp).fillMaxWidth().heightIn(min = 60.dp)
                    .shadow(4.dp, RoundedCornerShape(30.dp), ambientColor = Color.Black.copy(alpha = 0.08f), spotColor = Color.Black.copy(alpha = 0.08f))
                    .background(c.high, RoundedCornerShape(30.dp)).padding(start = 6.dp, end = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                if (recording) {
                    RecordingLine(recorder, slide, Modifier.weight(1f))
                } else {
                    IconButton(onClick = onAttach, modifier = Modifier.size(44.dp, 48.dp).testTag("attach")) {
                        Icon(painterResource(R.drawable.ic_add), stringResource(R.string.attach), Modifier.size(26.dp), tint = c.muted)
                    }
                    Field(draft, onDraft, onFormat, Modifier.weight(1f))
                    IconButton(onClick = { onPick(PickerTab.Stickers, "") }, modifier = Modifier.size(44.dp, 48.dp).testTag("stickers")) {
                        Icon(painterResource(R.drawable.ic_sticker), stringResource(R.string.stickers_and_gifs), tint = c.muted)
                    }
                    if (draft.isEmpty()) {
                        IconButton(onClick = onCamera, modifier = Modifier.size(44.dp, 48.dp).testTag("camera")) {
                            Icon(painterResource(R.drawable.ic_camera), stringResource(R.string.camera), tint = c.muted)
                        }
                    }
                }
                val sending = draft.isNotBlank() && !recording
                val send = {
                    val q = SlashXkcd.query(draft)
                    if (q != null) {
                        onDraft("")
                        onPick(PickerTab.Xkcd, q)
                    } else onSend()
                }
                if (sending) {
                    Box(
                        Modifier.padding(start = 4.dp).size(44.dp).clip(CircleShape).background(c.accentFill)
                            .combinedClickable(onClick = send, onLongClick = onSendLater,
                                onLongClickLabel = onSendLater?.let { stringResource(R.string.send_later) })
                            .testTag("send"),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(painterResource(R.drawable.ic_send), stringResource(R.string.send), Modifier.size(22.dp), tint = c.onAccentFill)
                    }
                } else {
                    Mic(recorder, recording, slide,
                        onStart = { recording = it },
                        onSlide = { s -> slide = s; if (s == VoiceSlide.Locked && recording) locked = true },
                        onUp = { cancelled ->
                            if (!locked) {
                                if (!cancelled && slide != VoiceSlide.Discarding) recorder.stop()?.let(onVoice) else recorder.cancel()
                                recording = false
                            }
                            slide = VoiceSlide.Holding
                        },
                    )
                }
            }
        }
    }
}

/** The field, with the Format menu on its selection and the formatted paste. */
@Composable
private fun Field(draft: String, onDraft: (String) -> Unit, onFormat: (DraftMark, Int, Int) -> Pair<String, Pair<Int, Int>>, modifier: Modifier) {
    val c = talkColours
    // The field keeps its own cursor. Words put there from outside (a
    // message being edited, a kept draft) leave the cursor at their end.
    var field by remember { mutableStateOf(TextFieldValue(draft, TextRange(draft.length))) }
    if (field.text != draft) field = TextFieldValue(draft, TextRange(draft.length))
    val view = LocalView.current
    val context = LocalContext.current
    val toolbar = remember(view) {
        FormatToolbar(view,
            format = { mark ->
                val (text, sel) = onFormat(mark, field.selection.min, field.selection.max)
                field = TextFieldValue(text, TextRange(sel.first, sel.second))
            },
            pasteFormatted = {
                val clip = (context.getSystemService(android.content.Context.CLIPBOARD_SERVICE) as android.content.ClipboardManager).primaryClip
                val item = clip?.takeIf { it.itemCount > 0 }?.getItemAt(0)
                val html = item?.htmlText
                val text = item?.text?.toString().orEmpty()
                val md = html?.let { Drafts.pasted(text, it) } ?: return@FormatToolbar false
                val sel = field.selection
                val t = field.text.replaceRange(sel.min, sel.max, md)
                field = TextFieldValue(t, TextRange(sel.min + md.length))
                onDraft(t)
                true
            })
    }
    Box(modifier.padding(start = 4.dp, top = 12.dp, bottom = 12.dp), contentAlignment = Alignment.CenterStart) {
        if (draft.isEmpty()) Text(stringResource(R.string.message), fontSize = 17.sp, color = c.muted)
        CompositionLocalProvider(LocalTextToolbar provides toolbar) {
            BasicTextField(
                field, { field = it; if (it.text != draft) onDraft(it.text) }, maxLines = 6,
                textStyle = MaterialTheme.typography.bodyLarge.copy(color = c.text, fontSize = 17.sp),
                cursorBrush = SolidColor(c.accent),
                keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
                modifier = Modifier.fillMaxWidth().testTag("field"),
            )
        }
    }
}

/**
 * The selection's floating menu (as the platform's own: Cut, Copy, Paste,
 * Select all) with Format, as Telegram's Android adds it. Paste first
 * tries the clipboard's formatting as Markdown.
 */
private class FormatToolbar(
    private val view: View,
    private val format: (DraftMark) -> Unit,
    private val pasteFormatted: () -> Boolean,
) : TextToolbar {
    private var mode: ActionMode? = null
    override var status: TextToolbarStatus = TextToolbarStatus.Hidden
        private set

    override fun showMenu(
        rect: Rect,
        onCopyRequested: (() -> Unit)?,
        onPasteRequested: (() -> Unit)?,
        onCutRequested: (() -> Unit)?,
        onSelectAllRequested: (() -> Unit)?,
    ) {
        mode?.finish()
        val actions = HashMap<Int, () -> Unit>()
        val callback = object : ActionMode.Callback2() {
            override fun onCreateActionMode(m: ActionMode, menu: Menu): Boolean {
                var id = 1
                fun add(title: Int, run: (() -> Unit)?) {
                    run ?: return
                    menu.add(Menu.NONE, id, id, title)
                    actions[id++] = run
                }
                add(android.R.string.cut, onCutRequested)
                add(android.R.string.copy, onCopyRequested)
                add(android.R.string.paste, onPasteRequested?.let { p -> { if (!pasteFormatted()) p() } })
                add(android.R.string.selectAll, onSelectAllRequested)
                // Format, over words chosen (Cut is offered only then).
                if (onCutRequested != null) {
                    val sub = menu.addSubMenu(Menu.NONE, id++, 100, R.string.format)
                    for (mark in DraftMark.entries) {
                        sub.add(Menu.NONE, id, id, markTitle(mark))
                        actions[id++] = { format(mark) }
                    }
                }
                return true
            }
            override fun onPrepareActionMode(m: ActionMode, menu: Menu) = false
            override fun onActionItemClicked(m: ActionMode, item: MenuItem): Boolean {
                val run = actions[item.itemId] ?: return false
                run()
                m.finish()
                return true
            }
            override fun onDestroyActionMode(m: ActionMode) {
                mode = null
                status = TextToolbarStatus.Hidden
            }
            override fun onGetContentRect(m: ActionMode, v: View, outRect: android.graphics.Rect) {
                outRect.set(rect.left.toInt(), rect.top.toInt(), rect.right.toInt(), rect.bottom.toInt())
            }
        }
        mode = view.startActionMode(callback, ActionMode.TYPE_FLOATING)
        status = TextToolbarStatus.Shown
    }

    override fun hide() {
        mode?.finish()
        mode = null
        status = TextToolbarStatus.Hidden
    }

    private fun markTitle(m: DraftMark) = when (m) {
        DraftMark.Bold -> R.string.format_bold
        DraftMark.Italic -> R.string.format_italic
        DraftMark.Strikethrough -> R.string.format_strike
        DraftMark.Monospace -> R.string.format_mono
        DraftMark.Link -> R.string.format_link
        DraftMark.Quote -> R.string.format_quote
    }
}

/** The microphone: held records; up locks; let go sends; slid left discards. */
@Composable
private fun Mic(
    recorder: VoiceRecorder,
    recording: Boolean,
    slide: VoiceSlide,
    onStart: (Boolean) -> Unit,
    onSlide: (VoiceSlide) -> Unit,
    onUp: (cancelled: Boolean) -> Unit,
) {
    val c = talkColours
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val density = LocalDensity.current
    val askMic = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {}
    val label = stringResource(R.string.record)
    Box(contentAlignment = Alignment.Center) {
        if (recording) {
            // The lock above the held microphone: slide up to lock.
            Column(
                Modifier.offset(y = (-96).dp).width(40.dp).clip(RoundedCornerShape(20.dp)).background(c.high)
                    .padding(vertical = 10.dp).testTag("lock-hint"),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Icon(painterResource(if (slide == VoiceSlide.Locked) R.drawable.ic_lock else R.drawable.ic_lock_open), null, Modifier.size(20.dp), tint = c.muted)
                Icon(painterResource(R.drawable.ic_chevron_up), null, Modifier.size(16.dp), tint = c.muted)
            }
        }
        Box(
            Modifier.padding(start = 4.dp).size(44.dp).clip(CircleShape)
                .background(if (recording) MaterialTheme.colorScheme.error else c.accentFill)
                .semantics { contentDescription = label }
                .testTag("mic")
                .pointerInput(Unit) {
                    awaitEachGesture {
                        val down = awaitFirstDown()
                        val granted = ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED
                        if (!granted) {
                            askMic.launch(Manifest.permission.RECORD_AUDIO)
                            return@awaitEachGesture
                        }
                        val started = runCatching { recorder.start(scope) }.isSuccess
                        onStart(started)
                        if (!started) return@awaitEachGesture
                        var dx = 0f
                        var dy = 0f
                        var cancelled = false
                        while (true) {
                            val event = awaitPointerEvent()
                            val change = event.changes.firstOrNull { it.id == down.id }
                            if (change == null) { cancelled = true; break }
                            val moved = change.positionChange()
                            dx += moved.x
                            dy += moved.y
                            with(density) { onSlide(VoiceSlide.of(dx.toDp().value, dy.toDp().value)) }
                            if (!change.pressed) break
                        }
                        onUp(cancelled)
                    }
                },
            contentAlignment = Alignment.Center,
        ) {
            Icon(painterResource(R.drawable.ic_mic_on), null, Modifier.size(22.dp), tint = c.onAccentFill)
        }
    }
}

/** Held: the red dot, the clock and the slide's hint in the field's place. */
@Composable
private fun RecordingLine(recorder: VoiceRecorder, slide: VoiceSlide, modifier: Modifier) {
    val c = talkColours
    Row(modifier.heightIn(min = 56.dp).padding(start = 14.dp), verticalAlignment = Alignment.CenterVertically) {
        RecordingDot(still = false)
        Spacer(Modifier.width(10.dp))
        Clock(recorder, Modifier.testTag("recording"))
        Spacer(Modifier.weight(1f))
        Icon(painterResource(R.drawable.ic_chevron_back), null, Modifier.size(16.dp), tint = if (slide == VoiceSlide.Discarding) MaterialTheme.colorScheme.error else c.muted)
        Text(
            stringResource(R.string.slide_to_cancel), fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis,
            color = if (slide == VoiceSlide.Discarding) MaterialTheme.colorScheme.error else c.muted,
        )
        Spacer(Modifier.weight(1f))
    }
}

/** The recording's time to the hundredth, as the mockups. */
@Composable
private fun Clock(recorder: VoiceRecorder, modifier: Modifier = Modifier) {
    var ms by remember { mutableLongStateOf(0L) }
    LaunchedEffect(recorder) {
        while (true) {
            ms = recorder.elapsedMs()
            delay(50)
        }
    }
    Text(clock(ms), fontSize = 17.sp, color = talkColours.text, modifier = modifier)
}

/** 0:04,21 */
fun clock(ms: Long): String = "%d:%02d,%02d".format(ms / 60_000, ms / 1000 % 60, ms / 10 % 100)

@Composable
private fun RecordingDot(still: Boolean) {
    val t = rememberInfiniteTransition(label = "dot")
    val a by t.animateFloat(1f, 0.3f, infiniteRepeatable(tween(700), androidx.compose.animation.core.RepeatMode.Reverse), label = "a")
    Box(Modifier.size(10.dp).alpha(if (still) 1f else a).clip(CircleShape).background(MaterialTheme.colorScheme.error))
}

/** Locked: the clock and the live waveform over Discard, pause and Send. */
@Composable
private fun LockedPanel(recorder: VoiceRecorder, onDiscard: () -> Unit, onSend: () -> Unit) {
    val c = talkColours
    val paused by recorder.paused.collectAsState()
    val levels by recorder.recent.collectAsState()
    Column(
        Modifier.padding(start = 12.dp, end = 12.dp, bottom = 12.dp).fillMaxWidth()
            .shadow(4.dp, RoundedCornerShape(30.dp), ambientColor = Color.Black.copy(alpha = 0.08f), spotColor = Color.Black.copy(alpha = 0.08f))
            .background(c.high, RoundedCornerShape(30.dp)).padding(12.dp).testTag("locked"),
    ) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 6.dp, vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            RecordingDot(still = paused)
            Spacer(Modifier.width(10.dp))
            Clock(recorder)
            Spacer(Modifier.weight(1f))
            Row(horizontalArrangement = Arrangement.spacedBy(2.dp), verticalAlignment = Alignment.CenterVertically) {
                for (v in levels.takeLast(32)) Box(Modifier.width(2.5.dp).height((4 + 18 * v / 255f).dp).clip(CircleShape).background(c.accent))
            }
        }
        Spacer(Modifier.height(10.dp))
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceBetween) {
            Row(Modifier.clip(RoundedCornerShape(20.dp)).clickable(onClick = onDiscard).padding(10.dp).testTag("discard"), verticalAlignment = Alignment.CenterVertically) {
                Icon(painterResource(R.drawable.ic_delete), null, Modifier.size(22.dp), tint = MaterialTheme.colorScheme.error)
                Spacer(Modifier.width(6.dp))
                Text(stringResource(R.string.discard), color = MaterialTheme.colorScheme.error, fontSize = 16.sp)
            }
            Box(
                Modifier.size(48.dp).clip(CircleShape).border(2.dp, MaterialTheme.colorScheme.error, CircleShape).clickable { recorder.togglePause() }.testTag("pause"),
                contentAlignment = Alignment.Center,
            ) {
                Icon(painterResource(if (paused) R.drawable.ic_mic_on else R.drawable.ic_pause),
                    stringResource(if (paused) R.string.record else R.string.pause), Modifier.size(22.dp), tint = MaterialTheme.colorScheme.error)
            }
            Box(
                Modifier.size(48.dp).clip(CircleShape).background(c.accentFill).clickable(onClick = onSend).testTag("send-voice"),
                contentAlignment = Alignment.Center,
            ) {
                Icon(painterResource(R.drawable.ic_send), stringResource(R.string.send), Modifier.size(22.dp), tint = c.onAccentFill)
            }
        }
    }
}

/** The preview of the draft's link over the bar, with its close. */
@Composable
private fun PreviewStrip(p: LinkPreviewDraft, onDismiss: () -> Unit) {
    val c = talkColours
    // As the reply's quote over the bar (ReplyBar).
    Row(
        Modifier.padding(horizontal = 12.dp).padding(bottom = 6.dp).fillMaxWidth().shadow(2.dp, RoundedCornerShape(20.dp))
            .background(c.high, RoundedCornerShape(20.dp)).padding(start = 12.dp, top = 8.dp, bottom = 8.dp).testTag("preview-strip"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(painterResource(R.drawable.ic_link), null, Modifier.size(20.dp), tint = c.accent)
        Column(Modifier.weight(1f).padding(start = 10.dp)) {
            Text(p.site.ifEmpty { p.title }, color = c.accent, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(p.title, color = c.muted, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        IconButton(onClick = onDismiss, modifier = Modifier.testTag("preview-close")) {
            Icon(painterResource(R.drawable.ic_close), stringResource(R.string.no_preview), tint = c.muted)
        }
    }
}
