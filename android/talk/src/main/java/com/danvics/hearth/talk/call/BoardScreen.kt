package com.danvics.hearth.talk.call

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculateCentroid
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChanged
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.toSize
import com.danvics.hearth.core.boardDark
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.ui.talkColours
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** Half the eraser's width on the screen. */
private val ERASER = 10.dp

/**
 * The call's whiteboard, over the whole screen: the way back to the call,
 * who speaks and the microphone at the top, the drawing, and the web's
 * tools at the foot. One finger draws, two move and zoom. No video is
 * drawn meanwhile, so LiveKit's adaptive stream has none sent to this
 * phone; the sound goes on.
 */
@Composable
fun BoardScreen(model: CallModel, ui: CallUi, onMicrophone: () -> Unit) {
    val board = model.board
    val now by board.ui.collectAsState()
    val colours = MaterialTheme.colorScheme
    val dark = talkColours.dark
    BackHandler(onBack = board::close)
    DisposableEffect(board) { onDispose { board.up() } }
    Column(Modifier.fillMaxSize().background(colours.surface).statusBarsPadding().navigationBarsPadding()) {
        Row(Modifier.fillMaxWidth().padding(4.dp), verticalAlignment = Alignment.CenterVertically) {
            Tool(R.drawable.ic_chevron_back, R.string.back_to_call, "board-back", onClick = board::close)
            Text(
                status(ui, now.saved), Modifier.weight(1f).padding(horizontal = 8.dp).testTag("board-status"), colours.onSurface,
                style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
            Tool(
                if (ui.microphone) R.drawable.ic_mic_on else R.drawable.ic_mic_off, if (ui.microphone) R.string.mute else R.string.unmute,
                "board-mic", on = !ui.microphone, onClick = onMicrophone,
            )
        }
        Box(Modifier.weight(1f).fillMaxWidth()) {
            Drawing(board, now, dark, Modifier.fillMaxSize())
            // A host's broadcast, over the drawing.
            ui.said?.let { Box(Modifier.align(Alignment.TopCenter).padding(start = 20.dp)) { Said(it, model::dismissSaid) } }
        }
        Tools(board, now, dark)
    }
    if (now.writing != null) Words(board)
}

/** Who speaks; what stands in the call's way or how the Save went before that. */
@Composable
private fun status(ui: CallUi, saved: BoardSaved?): String = when {
    saved == BoardSaved.ToChat -> stringResource(R.string.whiteboard_saved_to_chat)
    saved == BoardSaved.Again -> stringResource(R.string.whiteboard_saved)
    saved == BoardSaved.Failed -> stringResource(R.string.whiteboard_not_saved)
    ui.held -> stringResource(R.string.on_hold)
    ui.reconnecting -> stringResource(R.string.reconnecting)
    else -> ui.people.filter { it.speaking }.joinToString { it.name }.ifEmpty { ui.name }
}

@Composable
private fun Drawing(board: BoardModel, now: BoardUi, dark: Boolean, modifier: Modifier) {
    val density = LocalDensity.current.density
    val reach = ERASER.value * density
    var size by remember { mutableStateOf(Size.Zero) }
    var place by remember { mutableStateOf(BoardPlace(density)) }
    // The whole drawing shows until the person draws or moves it: from
    // then on it stays where they have it, whatever others draw.
    var touched by remember { mutableStateOf(false) }
    LaunchedEffect(size, now.scene, touched) {
        if (!touched && size != Size.Zero) place = BoardPlace.whole(now.scene, size, density)
    }
    val label = stringResource(R.string.whiteboard)
    val count = now.scene?.shapes?.size ?: 0
    // White as the web's, and its dark board (the core's `dark`).
    val ground = if (dark) Color(0xFF121212) else Color.White
    Canvas(
        modifier.onSizeChanged { size = it.toSize() }.clipToBounds().background(ground).testTag("call-board")
            .semantics { contentDescription = label; stateDescription = if (count == 1) "1 shape" else "$count shapes" }
            .pointerInput(board) {
                awaitEachGesture {
                    val first = awaitFirstDown()
                    first.consume()
                    touched = true
                    board.down(place.board(first.position))
                    var two = false
                    do {
                        val event = awaitPointerEvent()
                        val fingers = event.changes.count { it.pressed && it.previousPressed }
                        if (!two && event.changes.count { it.pressed } > 1) {
                            two = true
                            board.cancel()
                        }
                        if (two && fingers > 1) {
                            place = place.moved(event.calculateCentroid(useCurrent = false), event.calculateCentroid(), event.calculateZoom(), density)
                        } else if (!two) {
                            event.changes.firstOrNull { it.id == first.id && it.positionChanged() }?.let { c ->
                                board.move((c.historical.map { it.position } + c.position).map(place::board), (reach / place.scale).toDouble())
                            }
                        }
                        event.changes.forEach { it.consume() }
                    } while (event.changes.any { it.pressed })
                    if (!two) board.up((reach / place.scale).toDouble())
                }
            },
    ) {
        now.scene?.let { drawBoard(it.shapes, place, dark) }
        now.drawing?.let { drawBoard(listOf(it), place, dark) }
    }
}

/** The pen, the shapes behind one button, words, the eraser; the colour; Save. */
@Composable
private fun Tools(board: BoardModel, now: BoardUi, dark: Boolean) {
    val context = LocalContext.current
    Row(Modifier.fillMaxWidth().padding(4.dp).testTag("board-tools"), horizontalArrangement = Arrangement.SpaceEvenly) {
        Tool(R.drawable.ic_edit, R.string.board_pen, "board-pen", now.tool == BoardTool.Pen) { board.choose(BoardTool.Pen) }
        Menu({ open ->
            val shape = now.tool.takeIf { it in BoardTool.shapes }
            Tool(shape?.icon ?: R.drawable.ic_shapes, shape?.words ?: R.string.board_shapes, "board-shapes", on = shape != null, onClick = open)
        }) { close ->
            for (tool in BoardTool.shapes) {
                DropdownMenuItem(
                    text = { Text(stringResource(tool.words)) }, onClick = { board.choose(tool); close() },
                    modifier = Modifier.testTag("board-${tool.kind}"), leadingIcon = { Icon(painterResource(tool.icon), null, Modifier.size(24.dp)) },
                )
            }
        }
        Tool(R.drawable.ic_text_words, R.string.board_text, "board-text", now.tool == BoardTool.Text) { board.choose(BoardTool.Text) }
        Tool(R.drawable.ic_eraser, R.string.board_eraser, "board-eraser", now.tool == BoardTool.Eraser) { board.choose(BoardTool.Eraser) }
        Menu({ open ->
            val words = stringResource(R.string.board_colour)
            IconButton(open, Modifier.size(48.dp).testTag("board-colour").semantics { contentDescription = words }) { Swatch(now.colour, dark) }
        }) { close ->
            BoardModel.COLOURS.zip(NAMES).forEach { (colour, name) ->
                DropdownMenuItem(
                    text = { Text(stringResource(name)) }, onClick = { board.choose(colour); close() },
                    modifier = Modifier.testTag("board-$colour").semantics { selected = colour == now.colour }, leadingIcon = { Swatch(colour, dark) },
                )
            }
        }
        Tool(R.drawable.ic_save, R.string.save_to_chat, "board-save", enabled = !now.saving && now.scene?.shapes?.isNotEmpty() == true) {
            board.save { scene -> withContext(Dispatchers.IO) { boardPicture(scene, context.cacheDir) } }
        }
    }
}

private val NAMES = listOf(R.string.board_black, R.string.board_red, R.string.board_green, R.string.board_blue, R.string.board_orange)

private val BoardTool.icon: Int
    get() = when (this) {
        BoardTool.Rectangle -> R.drawable.ic_shape_rectangle
        BoardTool.Ellipse -> R.drawable.ic_shape_ellipse
        BoardTool.Diamond -> R.drawable.ic_shape_diamond
        BoardTool.Line -> R.drawable.ic_shape_line
        else -> R.drawable.ic_shape_arrow
    }

private val BoardTool.words: Int
    get() = when (this) {
        BoardTool.Rectangle -> R.string.board_rectangle
        BoardTool.Ellipse -> R.string.board_ellipse
        BoardTool.Diamond -> R.string.board_diamond
        BoardTool.Line -> R.string.board_line
        else -> R.string.board_arrow
    }

/** A button with a menu over it. */
@Composable
private fun Menu(button: @Composable (open: () -> Unit) -> Unit, items: @Composable (close: () -> Unit) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        button { open = true }
        DropdownMenu(open, onDismissRequest = { open = false }) { items { open = false } }
    }
}

/** A colour as it is drawn on this board. */
@Composable
private fun Swatch(colour: String, dark: Boolean) {
    val shown = remember(colour, dark) { colour(if (dark) boardDark(colour) else colour) ?: Color.Black }
    Box(Modifier.size(24.dp).clip(CircleShape).background(shown).border(1.dp, MaterialTheme.colorScheme.outline, CircleShape))
}

/** A button of the bars, filled while [on]. */
@Composable
private fun Tool(icon: Int, label: Int, tag: String, on: Boolean = false, enabled: Boolean = true, onClick: () -> Unit) {
    val colours = MaterialTheme.colorScheme
    IconButton(
        onClick, Modifier.size(48.dp).testTag(tag).semantics { role = Role.Button; selected = on }, enabled,
        IconButtonDefaults.iconButtonColors(
            containerColor = if (on) colours.secondaryContainer else Color.Transparent,
            contentColor = if (on) colours.onSecondaryContainer else colours.onSurface,
        ),
    ) { Icon(painterResource(icon), stringResource(label), Modifier.size(24.dp)) }
}

/** The words to put where the person touched. */
@Composable
private fun Words(board: BoardModel) {
    var words by remember { mutableStateOf("") }
    val field = remember { FocusRequester() }
    LaunchedEffect(Unit) { field.requestFocus() }
    AlertDialog(
        onDismissRequest = { board.write("") },
        text = {
            OutlinedTextField(
                words, { words = it }, Modifier.fillMaxWidth().focusRequester(field).testTag("board-words"),
                label = { Text(stringResource(R.string.board_text)) }, maxLines = 6,
            )
        },
        confirmButton = { TextButton({ board.write(words) }, Modifier.testTag("board-words-done")) { Text(stringResource(R.string.done)) } },
        dismissButton = { TextButton({ board.write("") }) { Text(stringResource(R.string.cancel)) } },
    )
}
