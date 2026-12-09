package com.danvics.hearth.notes

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.TextFieldBuffer
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isShiftPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.core.NoteLineKind

/** The width one list level indents by, and the marker's column. */
private val LEVEL = 26.dp

/**
 * A keystroke's two times, logged as the speed lane reads them
 * (`hearth.timing`): to the frame that draws it (`notes-keystroke`, which
 * includes waiting for that frame's vsync), and the work done for it
 * inside that frame (`notes-keystroke-work`: from the later of the key and
 * the frame's vsync to the line drawn). The work is what must fit in a
 * frame for typing to keep the frame rate; the wait is the display's.
 */
object KeySpan {
    private var start = 0L

    /** The vsync time of the first frame after the key (a frame callback
     *  posted with the key runs at that frame's start). */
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
        android.util.Log.i("hearth.timing", "${NotesModel.KEY_SPAN} ${"%.1f".format((now - s) / 1e6)}")
        android.util.Log.i("hearth.timing", "${NotesModel.KEY_SPAN}-work ${"%.1f".format((now - from) / 1e6)}")
    }
}

/**
 * Every text field of the open page by its key (lines' and cells'): its
 * state and its focus requester, made when the line is first shown and
 * kept while the page is open, so scrolling a line away and back keeps
 * its caret, and the page model can put the caret in any line.
 */
class Fields {
    private val states = HashMap<Long, TextFieldState>()
    private val requesters = HashMap<Long, FocusRequester>()

    fun state(key: Long, text: String): TextFieldState = states.getOrPut(key) { TextFieldState(text) }

    fun stateOrNull(key: Long): TextFieldState? = states[key]

    fun requester(key: Long): FocusRequester = requesters.getOrPut(key) { FocusRequester() }

    /**
     * Brings [state] to the model's [want] (another's change, a split, a
     * correction), moving its caret as the change moves the text around
     * it. A field already holding [want] (the person's own typing) is left
     * alone, so its IME composition is never disturbed.
     */
    fun sync(state: TextFieldState, want: String) {
        val have = state.text.toString()
        if (have == want) return
        val c = changeOf(have, want, state.selection.max)
        fun map(p: Int) = when {
            p <= c.at -> p
            p >= c.at + c.removed -> p + c.inserted.length - c.removed
            else -> c.at + c.inserted.length
        }.coerceIn(0, want.length)
        val sel = state.selection
        state.edit {
            replace(0, length, want)
            selection = TextRange(map(sel.start), map(sel.end))
        }
    }
}

/**
 * The person's typing in a line's field, before the field takes it: the
 * change is made to the page model (the marks move with the text, the
 * core is told), and a Return becomes a new line (the field keeps the
 * part before it).
 */
private class LineInput(private val model: PageModel, private val key: Long) : InputTransformation {
    override fun TextFieldBuffer.transformInput() {
        val old = originalText
        val now = asCharSequence()
        if (old.length == now.length && old.toString() == now.toString()) return
        KeySpan.begin()
        val kept = model.type(key, changeOf(old, now, selection.max)) ?: return
        replace(0, length, kept)
        selection = TextRange(kept.length)
    }
}

/**
 * A line of text: its marker (a bullet, a number, a checkbox), its quote
 * bars, and its field. Backspace at the start and Tab (a hardware
 * keyboard's) go to the page model; [onFocus] tells the screen which
 * line the format bar acts on.
 */
@Composable
fun TextLine(
    line: Line,
    number: Int,
    model: PageModel,
    fields: Fields,
    type: PageType,
    onPaste: (key: Long, clip: Clip, plain: Boolean) -> Unit,
    onFocus: (Long) -> Unit,
) {
    val state = fields.state(line.key, line.styled.text)
    LaunchedEffect(line.styled.text) { fields.sync(state, line.styled.text) }
    val styled = rememberUpdatedState(line.styled)
    val output = remember(line.key, type) { MarksOutput(styled, type) }
    val input = remember(line.key) { LineInput(model, line.key) }
    val ticked = line.kind == NoteLineKind.TASK && line.checked
    val base = type.of(line.kind, line.level).let { if (ticked) it.copy(color = type.muted) else it }
    val quoteColour = MaterialTheme.colorScheme.outline
    val density = LocalDensity.current
    val context = LocalContext.current
    val pastePlain = stringResource(R.string.paste_plain)
    Row(
        Modifier
            .fillMaxWidth()
            .padding(horizontal = 20.dp)
            .drawBehind {
                // One bar per quote level, at the line's start.
                for (q in 0 until line.quote) {
                    val x = with(density) { (q * 14 + 1).dp.toPx() }
                    drawLine(quoteColour, Offset(x, 2f), Offset(x, size.height - 2f), strokeWidth = with(density) { 3.dp.toPx() })
                }
            }
            .padding(start = (line.quote * 14).dp, top = topSpace(line), bottom = 2.dp)
            .testTag("line:${line.key}"),
        verticalAlignment = Alignment.Top,
    ) {
        if (line.isItem || line.cont) {
            Spacer(Modifier.width(LEVEL * (line.depth - 1).coerceAtLeast(0)))
            Marker(line, number, type, model.canEdit) { model.toggleChecked(line.key) }
        }
        val code = line.kind == NoteLineKind.CODE || line.kind == NoteLineKind.MARKDOWN
        BasicTextField(
            state = state,
            modifier = Modifier
                .weight(1f)
                .then(if (code) Modifier.background(type.codeFill, RoundedCornerShape(8.dp)).padding(horizontal = 12.dp, vertical = 8.dp) else Modifier)
                .focusRequester(fields.requester(line.key))
                .onFocusChanged { if (it.isFocused) onFocus(line.key) }
                // Paste goes to the editor: read by the core, put in here.
                .then(if (model.canEdit) Modifier.pasteInNote(context, pastePlain) { clip, plain -> onPaste(line.key, clip, plain) } else Modifier)
                // The keystroke's span ends with the frame that draws it.
                .drawWithContent {
                    drawContent()
                    KeySpan.drawn()
                }
                .onPreviewKeyEvent { e ->
                    if (e.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
                    when {
                        e.key == Key.Backspace && state.selection == TextRange(0) -> {
                            model.backspaceAtStart(line.key)
                            true
                        }
                        e.key == Key.Tab && line.isItem -> {
                            model.indent(line.key, if (e.isShiftPressed) -1 else 1)
                            true
                        }
                        else -> false
                    }
                }
                .testTag("field:${line.key}"),
            readOnly = !model.canEdit,
            inputTransformation = input,
            outputTransformation = output,
            textStyle = base,
            keyboardOptions = KeyboardOptions(capitalization = if (code) KeyboardCapitalization.None else KeyboardCapitalization.Sentences),
            cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
        )
    }
}

/** Space above a line: a heading stands off what is above it. */
private fun topSpace(line: Line): Dp = when (line.kind) {
    NoteLineKind.HEADING -> if (line.level <= 2) 12.dp else 8.dp
    NoteLineKind.CODE -> 6.dp
    else -> 2.dp
}

/** A list item's marker in its column: the bullet for its depth, its
 *  number, or a round checkbox (Apple Notes' circle) that ticks it. */
@Composable
private fun Marker(line: Line, number: Int, type: PageType, canEdit: Boolean, onTick: () -> Unit) {
    // The column and the box grow with the text size, as the text does.
    val lineHeight = with(LocalDensity.current) { type.body.lineHeight.toDp() }
    Box(Modifier.width(maxOf(LEVEL, lineHeight + 4.dp)).heightIn(min = lineHeight), contentAlignment = Alignment.CenterStart) {
        when {
            line.cont -> Unit
            line.kind == NoteLineKind.TASK -> {
                Icon(
                    painterResource(if (line.checked) R.drawable.ic_task_on else R.drawable.ic_task_off),
                    stringResource(R.string.checklist),
                    Modifier
                        .size(lineHeight * 0.88f)
                        .toggleable(value = line.checked, enabled = canEdit, role = Role.Checkbox) { onTick() }
                        .testTag("task:${line.key}"),
                    tint = if (line.checked) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outline,
                )
            }
            line.kind == NoteLineKind.NUMBERED -> Text("$number.", style = type.body)
            else -> Text(BULLETS[(line.depth - 1).coerceAtLeast(0) % BULLETS.size], style = type.body)
        }
    }
}

/** The bullets by depth, as the web draws nested lists. */
private val BULLETS = listOf("•", "◦", "▪")

/** A plain icon button of the Notes bars (Material's IconButton): the
 *  icon in the text colour, or in [tint]; dimmed while [enabled] is
 *  false (nothing to undo). */
@Composable
fun BarIcon(icon: Int, label: String, tag: String, enabled: Boolean = true, tint: androidx.compose.ui.graphics.Color? = null, onClick: () -> Unit) {
    androidx.compose.material3.IconButton(onClick = onClick, enabled = enabled, modifier = Modifier.testTag(tag)) {
        Icon(
            painterResource(icon), label,
            tint = (tint ?: MaterialTheme.colorScheme.onSurface).let { if (enabled) it else it.copy(alpha = 0.38f) },
        )
    }
}
