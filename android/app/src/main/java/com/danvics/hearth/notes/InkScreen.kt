package com.danvics.hearth.notes

import android.util.Log
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.withFrameNanos
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import com.danvics.hearth.R
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.inkTools
import com.danvics.hearth.ui.hearthColours
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.util.Collections

/** Every finished stroke's ink latency in this process (ms: the input
 *  event to its update handed to the front buffer), for the UI test. */
object InkLatency {
    val samples: MutableList<Double> = Collections.synchronizedList(ArrayList())
}

/**
 * A drawing of the page, full screen: the canvas ([InkCanvasView]), undo,
 * redo and Done above it; the pen, highlighter and eraser, the colours
 * and the width below. Saved through the core a moment after drawing
 * stops and on leaving, merged by stroke id with what others drew
 * (`notesSaveInk`); the saves run in [work], so leaving never loses the
 * last stroke.
 */
@Composable
fun InkScreen(core: HearthInterface, files: PageFiles, src: String, work: CoroutineScope, onClose: () -> Unit) {
    val path = remember(src) { files.path(src) }
    // Drawn here before (its save may still be on its way): as drawn.
    val model by produceState<InkModel?>(null, src) { value = (InkSaves.latest(src) ?: files.ink(src))?.let(::InkModel) }
    val tools = remember { inkTools() }
    var tool by remember { mutableStateOf(InkTool.Pen) }
    var pen by remember { mutableStateOf(tools.pens.first()) }
    var highlighter by remember { mutableStateOf(tools.highlighters.first()) }
    var widthIndex by remember { mutableStateOf(1) }
    var view by remember { mutableStateOf<InkCanvasView?>(null) }
    val m = model

    /** Sends what changed; the screen's view is drawn again with the merge. */
    suspend fun save(model: InkModel) {
        if (!model.unsaved) return
        val (drawing, added, erased) = model.takeChanges()
        try {
            val written = withContext(Dispatchers.IO) { core.notesSaveInk(path, drawing, added, erased) }
            withContext(Dispatchers.Main) {
                model.saved(written)
                InkSaves.keep(src, model.drawing())
                view?.redraw()
            }
        } catch (e: CoreException) {
            Log.w("hearth.notes", "drawing not saved", e)
            withContext(Dispatchers.Main) { model.giveBack(added, erased) }
        }
    }

    var closing by remember { mutableStateOf(false) }
    val settling = rememberCoroutineScope()
    val close = rememberUpdatedState {
        if (closing) return@rememberUpdatedState
        closing = true
        m?.let {
            // The page shows what was drawn at once; the save follows.
            InkSaves.keep(src, it.drawing())
            work.launch(Dispatchers.Main) { save(it) }
        }
        // The canvas goes only once androidx.ink has handed every stroke
        // back (it does so after a pause of its own), then a frame after
        // letting go of the front buffer.
        val v = view
        if (v == null) {
            onClose()
        } else {
            settling.launch {
                val until = System.currentTimeMillis() + InkCanvasView.SETTLE_MS
                while (!v.settled && System.currentTimeMillis() < until) delay(16)
                v.release()
                withFrameNanos { }
                onClose()
            }
        }
    }
    BackHandler { close.value() }
    if (m != null) {
        LaunchedEffect(m.changes) {
            if (m.changes == 0) return@LaunchedEffect
            delay(SAVE_AFTER_MS)
            save(m)
        }
        LaunchedEffect(m.strokes) { view?.redraw() }
    }

    Surface(Modifier.fillMaxSize().testTag("ink-screen"), color = MaterialTheme.colorScheme.background) {
        Column(Modifier.fillMaxSize()) {
            Row(
                Modifier.fillMaxWidth().statusBarsPadding().padding(horizontal = 16.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                RoundIcon(R.drawable.ic_arrow_back, stringResource(R.string.back), "ink-back") { close.value() }
                Spacer(Modifier.weight(1f))
                if (m != null) {
                    RoundIcon(R.drawable.ic_undo, stringResource(R.string.undo), "ink-undo", enabled = m.canUndo) { m.undo() }
                    RoundIcon(R.drawable.ic_redo, stringResource(R.string.redo), "ink-redo", enabled = m.canRedo) { m.redo() }
                }
                DoneButton("ink-done") { close.value() }
            }
            Box(Modifier.weight(1f).fillMaxWidth()) {
                if (m == null) {
                    CircularProgressIndicator(Modifier.align(Alignment.Center).size(28.dp), strokeWidth = 2.dp)
                } else {
                    val dark = androidx.compose.foundation.isSystemInDarkTheme()
                    val text = MaterialTheme.colorScheme.onSurface.toArgb()
                    val paper = MaterialTheme.colorScheme.background.toArgb()
                    val widths = if (tool == InkTool.Highlighter) tools.highlighterWidths else tools.penWidths
                    AndroidView(
                        factory = { ctx ->
                            InkCanvasView(ctx, m, dark, text, paper).also { v ->
                                v.onLatency = { ms ->
                                    InkLatency.samples.add(ms)
                                    Log.i("hearth.timing", "ink-latency ${"%.1f".format(ms)}")
                                }
                                view = v
                            }
                        },
                        // Leaving: the front buffer's strokes let go before the
                        // view leaves the window.
                        onRelease = { v -> v.release() },
                        update = { v ->
                            v.tool = tool
                            v.colour = if (tool == InkTool.Highlighter) highlighter else pen
                            v.penWidth = widths[widthIndex.coerceIn(0, widths.lastIndex)]
                        },
                        modifier = Modifier.fillMaxSize().testTag("ink-canvas"),
                    )
                }
            }
            ToolBar(
                tool = tool,
                colours = if (tool == InkTool.Highlighter) tools.highlighters else tools.pens,
                colour = if (tool == InkTool.Highlighter) highlighter else pen,
                widthIndex = widthIndex,
                onTool = { tool = it },
                onColour = { if (tool == InkTool.Highlighter) highlighter = it else pen = it },
                onWidth = { widthIndex = (widthIndex + 1) % 3 },
            )
        }
    }
}

/** A drawing is saved this long after the last stroke (the web's pace). */
private const val SAVE_AFTER_MS = 1500L

/** The round accent Done (Apple Notes' yellow check, in Hearth's accent). */
@Composable
fun DoneButton(tag: String, onClick: () -> Unit) {
    Surface(
        onClick = onClick,
        modifier = Modifier.size(44.dp).testTag(tag),
        shape = CircleShape,
        color = MaterialTheme.colorScheme.primary,
        contentColor = MaterialTheme.colorScheme.onPrimary,
        shadowElevation = 2.dp,
    ) {
        Box(contentAlignment = Alignment.Center) { Icon(painterResource(R.drawable.ic_check), stringResource(R.string.done), Modifier.size(24.dp)) }
    }
}

/** The drawing's tools in a floating pill: pen, highlighter, eraser, the
 *  tool's colours, and its width (a tap moves to the next of three). */
@Composable
private fun ToolBar(
    tool: InkTool,
    colours: List<String>,
    colour: String,
    widthIndex: Int,
    onTool: (InkTool) -> Unit,
    onColour: (String) -> Unit,
    onWidth: () -> Unit,
) {
    Surface(
        Modifier.fillMaxWidth().navigationBarsPadding().padding(horizontal = 12.dp, vertical = 8.dp).height(56.dp),
        shape = CircleShape,
        color = MaterialTheme.colorScheme.background,
        border = BorderStroke(1.dp, hearthColours.edge),
    ) {
        Row(Modifier.padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            ToolButton(R.drawable.ic_pen, R.string.pen, tool == InkTool.Pen, "ink-pen") { onTool(InkTool.Pen) }
            ToolButton(R.drawable.ic_highlighter, R.string.highlighter, tool == InkTool.Highlighter, "ink-highlighter") { onTool(InkTool.Highlighter) }
            ToolButton(R.drawable.ic_eraser, R.string.eraser, tool == InkTool.Eraser, "ink-eraser") { onTool(InkTool.Eraser) }
            Spacer(Modifier.weight(1f))
            if (tool != InkTool.Eraser) {
                for ((n, c) in colours.withIndex()) {
                    val on = c == colour
                    Box(
                        Modifier
                            .size(28.dp)
                            .clickable(role = Role.RadioButton) { onColour(c) }
                            .semantics { selected = on; contentDescription = c }
                            .testTag("ink-colour-$n"),
                        contentAlignment = Alignment.Center,
                    ) {
                        Box(
                            Modifier
                                .size(if (on) 22.dp else 18.dp)
                                .background(androidx.compose.ui.graphics.Color(0xFF000000 or c.removePrefix("#").toLong(16)), CircleShape)
                                .then(if (on) Modifier.border(2.dp, MaterialTheme.colorScheme.background, CircleShape) else Modifier),
                        )
                    }
                }
                Spacer(Modifier.width(4.dp))
                Box(
                    Modifier.size(36.dp).clickable(role = Role.Button, onClick = onWidth).semantics { contentDescription = "width ${widthIndex + 1}" }.testTag("ink-width"),
                    contentAlignment = Alignment.Center,
                ) {
                    Box(Modifier.size((6 + widthIndex * 5).dp).background(MaterialTheme.colorScheme.onSurface, CircleShape))
                }
            }
        }
    }
}

@Composable
private fun ToolButton(icon: Int, label: Int, on: Boolean, tag: String, onClick: () -> Unit) {
    val text = stringResource(label)
    Box(
        Modifier
            .size(40.dp)
            .background(if (on) hearthColours.fillStrong else MaterialTheme.colorScheme.background, CircleShape)
            .clickable(role = Role.RadioButton, onClick = onClick)
            .semantics { selected = on; contentDescription = text }
            .testTag(tag),
        contentAlignment = Alignment.Center,
    ) {
        Icon(painterResource(icon), null, Modifier.size(22.dp), tint = if (on) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface)
    }
}
