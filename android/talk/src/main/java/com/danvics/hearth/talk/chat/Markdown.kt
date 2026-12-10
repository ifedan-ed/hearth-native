package com.danvics.hearth.talk.chat

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.model.Link
import com.danvics.hearth.talk.model.MdAlign
import com.danvics.hearth.talk.model.MdBlock
import com.danvics.hearth.talk.model.MdKind
import com.danvics.hearth.talk.model.MdSpan
import com.danvics.hearth.talk.ui.talkColours
import kotlin.math.roundToInt
import kotlinx.coroutines.delay

/*
 * A message's words drawn from the core's blocks (model/Markdown.kt:
 * Hearth's docs/talk-markdown.md read once for both apps): paragraphs,
 * headings, lists with their marks and tasks' boxes, quotes behind a bar,
 * code in its own box with Copy code, rules and tables. Everything is
 * Compose's own text and layouts: the system's font scale, TalkBack
 * reading what is there.
 *
 * The time and ticks stand at the end of the last line when the message
 * ends in words and they fit there, else on a line of their own.
 */

/** What a text with links does with touches: a link tapped, a tap beside
 *  the links, a hold. Null where the text takes no touches (the bubble
 *  under it does). */
internal class TextTouch(val onLink: (Link) -> Unit, val onTap: () -> Unit, val onLongPress: () -> Unit)

/** How the words of one bubble are drawn. */
internal data class WordsLook(
    val ink: Color,
    /** A link's style: the accent on others' bubbles; the text's own
     *  colour, underlined, on one's own. */
    val link: SpanStyle,
    /** The wash behind code. */
    val code: Color,
    val bar: Color,
    val italic: Boolean,
)

/** The annotation a link's run carries: its place in the text's links. */
private const val LINK_TAG = "link"

/** [spans] with their styles: bold in semibold (as the web's 600), code
 *  in the monospaced face on a wash, a link in [look]'s style, numbered
 *  into [links]. */
private fun annotated(spans: List<MdSpan>, links: MutableList<Link>, look: WordsLook): AnnotatedString = buildAnnotatedString {
    for (s in spans) {
        val link = s.link
        val lines = listOfNotNull(
            TextDecoration.LineThrough.takeIf { s.strike },
            look.link.textDecoration.takeIf { link != null },
        )
        val style = SpanStyle(
            color = if (link != null) look.link.color else Color.Unspecified,
            fontWeight = if (s.bold) FontWeight.SemiBold else null,
            fontStyle = if (s.italic) FontStyle.Italic else null,
            fontFamily = if (s.code) FontFamily.Monospace else null,
            background = if (s.code) look.code else Color.Unspecified,
            textDecoration = if (lines.isEmpty()) null else TextDecoration.combine(lines),
        )
        if (link != null) {
            links += link
            pushStringAnnotation(LINK_TAG, (links.size - 1).toString())
        }
        withStyle(style) { append(s.text) }
        if (link != null) pop()
    }
}

/** A text's words and the links its annotations number. */
private class Linked(val text: AnnotatedString, val links: List<Link>)

@Composable
private fun linked(spans: List<MdSpan>, look: WordsLook): Linked = remember(spans, look) {
    val links = ArrayList<Link>()
    Linked(annotated(spans, links, look), links)
}

/** The link drawn at [at] in a laid-out text: its annotation's number, or
 *  null where no link's letter is (the end of a short line, the gaps). */
private fun linkAt(text: AnnotatedString, layout: TextLayoutResult, at: Offset): Int? {
    val near = layout.getOffsetForPosition(at)
    // The offset is a caret's, between two letters: the touch is on one.
    val letter = listOf(near - 1, near).firstOrNull { it in text.indices && layout.getBoundingBox(it).contains(at) } ?: return null
    return text.getStringAnnotations(LINK_TAG, letter, letter + 1).firstOrNull()?.item?.toIntOrNull()
}

/**
 * Text with a trailer (the time and ticks) set at the end of its last line
 * when it fits there, else on a line of its own, as messaging apps do; no
 * [meta], the text alone. A word wider than the bubble (a long address, a
 * key) breaks anywhere, as Compose's text does when a line has no other
 * place to break. Links take their own taps when [touch] is given; the
 * text then answers the bubble's other gestures too, as a touch on it
 * never reaches the bubble.
 */
@Composable
internal fun WordsWithMeta(
    spans: List<MdSpan>, style: TextStyle, look: WordsLook, touch: TextTouch?, modifier: Modifier = Modifier,
    meta: (@Composable () -> Unit)?,
) {
    val words = linked(spans, look)
    val text = words.text
    var layout: TextLayoutResult? = null
    // The last layout, for the touches (which come after the drawing).
    val laid = remember { arrayOfNulls<TextLayoutResult>(1) }
    val touched by rememberUpdatedState(touch)
    val links by rememberUpdatedState(words.links)
    val gap = with(LocalDensity.current) { 10.dp.roundToPx() }
    Layout(modifier = modifier, content = {
        Text(
            text, style = style, onTextLayout = { layout = it; laid[0] = it },
            modifier = if (touch == null || words.links.isEmpty()) Modifier else Modifier.pointerInput(text) {
                detectTapGestures(
                    onLongPress = { touched?.onLongPress?.invoke() },
                    onTap = { at ->
                        val link = laid[0]?.let { linkAt(text, it, at) }?.let(links::getOrNull)
                        if (link != null) touched?.onLink?.invoke(link) else touched?.onTap?.invoke()
                    },
                )
            }.testTag("linked-text"),
        )
        meta?.invoke()
    }) { measurables, constraints ->
        val t = measurables[0].measure(constraints)
        val mt = measurables.getOrNull(1)?.measure(constraints.copy(minWidth = 0, minHeight = 0))
            ?: return@Layout layout(t.width, t.height) { t.place(0, 0) }
        val l = layout
        val lastWidth = l?.let { it.getLineRight(it.lineCount - 1) - it.getLineLeft(it.lineCount - 1) }?.roundToInt() ?: t.width
        val inline = lastWidth + gap + mt.width <= constraints.maxWidth
        val width = if (inline) maxOf(t.width, lastWidth + gap + mt.width) else maxOf(t.width, mt.width)
        val height = if (inline) t.height else t.height + mt.height
        layout(width, height) {
            t.place(0, 0)
            mt.place(width - mt.width, height - mt.height - if (inline) 1 else 0)
        }
    }
}

/** The gap above a block: a blank line's worth, less between a list's own lines. */
private fun gapAbove(above: MdBlock?, block: MdBlock) = when {
    above == null -> 0.dp
    above.depth > 0 && block.depth > 0 -> 3.dp
    else -> 8.dp
}

/**
 * A message's [blocks], the [meta] at the end of the last line when the
 * message ends in words, else on a line of its own under them.
 */
@Composable
internal fun MessageBlocks(blocks: List<MdBlock>, base: TextStyle, look: WordsLook, touch: TextTouch?, meta: @Composable () -> Unit) {
    val style = base.copy(color = look.ink, fontStyle = if (look.italic) FontStyle.Italic else null)
    Column {
        blocks.forEachIndexed { i, block ->
            val above = blocks.getOrNull(i - 1)
            val gap = gapAbove(above, block)
            // A quote's bar runs through the gap between two of its
            // blocks, and stops where the quote does.
            val joined = minOf(block.quote, above?.quote ?: 0) > 0
            val place = Modifier.padding(top = if (joined) 0.dp else gap).quoteBars(block.quote, look.bar).padding(top = if (joined) gap else 0.dp)
            val trailer = meta.takeIf { i == blocks.lastIndex && block.endsInWords }
            Box(place) { Block(block, style, look, touch, trailer) }
        }
        if (blocks.lastOrNull()?.endsInWords != true) {
            Box(Modifier.fillMaxWidth().padding(top = 3.dp), contentAlignment = Alignment.CenterEnd) { meta() }
        }
    }
}

/** The bars of [depth] quotes at the start edge, the content beside them. */
private fun Modifier.quoteBars(depth: Int, colour: Color): Modifier = if (depth <= 0) this else drawBehind {
    val (w, step) = 3.dp.toPx() to 11.dp.toPx()
    repeat(depth) { i ->
        val x = if (layoutDirection == LayoutDirection.Ltr) i * step else size.width - i * step - w
        drawRoundRect(colour, Offset(x, 0f), Size(w, size.height), CornerRadius(w / 2))
    }
}.padding(start = 11.dp * depth)

/** A list's indentation per level. */
private val Indent = 20.dp

/** One block. */
@Composable
private fun Block(b: MdBlock, style: TextStyle, look: WordsLook, touch: TextTouch?, meta: (@Composable () -> Unit)?) {
    val c = talkColours
    when (val kind = b.kind) {
        MdKind.Paragraph -> WordsWithMeta(b.spans, style, look, touch, Modifier.padding(start = Indent * b.depth), meta)
        // "#" a step over the words, "##" half a step, the rest the
        // words' size in semibold (docs/talk-markdown.md).
        is MdKind.Heading -> WordsWithMeta(
            b.spans,
            style.copy(
                fontWeight = FontWeight.SemiBold,
                fontSize = when (kind.level) { 1 -> 20.sp; 2 -> 18.sp; else -> style.fontSize },
                lineHeight = when (kind.level) { 1 -> 26.sp; 2 -> 24.sp; else -> style.lineHeight },
            ),
            look, touch, meta = meta,
        )
        is MdKind.Item -> Row(Modifier.padding(start = Indent * (b.depth - 1).coerceAtLeast(0))) {
            Box(Modifier.width(Indent)) {
                when {
                    kind.checked != null -> TaskBox(kind.checked, c.accentFill, look.ink.copy(alpha = 0.6f))
                    kind.number != null -> Text("${kind.number}.", style = style, maxLines = 1, softWrap = false)
                    else -> Text("•", style = style)
                }
            }
            WordsWithMeta(b.spans, style, look, touch, Modifier.weight(1f, fill = false), meta)
        }
        MdKind.Code -> CodeBlock(b.text, look)
        MdKind.Rule -> Box(Modifier.fillMaxWidth().padding(vertical = 4.dp).height(1.dp).background(c.line))
        MdKind.Table -> TableBlock(b, style, look)
    }
}

/** A task's box: empty, or filled with the accent and ticked. It only
 *  shows (as on the web): it cannot be pressed. */
@Composable
private fun TaskBox(checked: Boolean, fill: Color, edge: Color) {
    val label = stringResource(if (checked) R.string.task_done else R.string.task_open)
    val side = with(LocalDensity.current) { 15.sp.toDp() }
    Canvas(Modifier.padding(top = 3.dp).size(side).semantics { contentDescription = label }) {
        val r = CornerRadius(3.5.dp.toPx())
        if (checked) {
            drawRoundRect(fill, cornerRadius = r)
            val s = size.width
            val tick = Path().apply { moveTo(s * 0.24f, s * 0.53f); lineTo(s * 0.43f, s * 0.71f); lineTo(s * 0.77f, s * 0.30f) }
            drawPath(tick, Color.White, style = Stroke(1.6.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round))
        } else {
            val w = 1.5.dp.toPx()
            drawRoundRect(edge, Offset(w / 2, w / 2), Size(size.width - w, size.height - w), r, style = Stroke(w))
        }
    }
}

/**
 * A code block: its text as typed in a box of its own, which scrolls
 * sideways when a line is wider than the bubble, with Copy code (the code
 * alone goes to the clipboard). Nothing is highlighted and the language is
 * not shown, as on the web. A long block is drawn whole: a box that
 * scrolls down inside the chat's own scrolling is hard to use with a
 * finger.
 */
@Composable
private fun CodeBlock(text: String, look: WordsLook) {
    @Suppress("DEPRECATION") val clipboard = LocalClipboardManager.current
    var copied by remember { mutableStateOf(false) }
    LaunchedEffect(copied) {
        if (copied) {
            delay(1500)
            copied = false
        }
    }
    // The code scrolls in its own column, the button in the next: a long
    // line never runs under the button.
    Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp)).background(look.code).testTag("code-block")) {
        Text(
            text, color = look.ink, fontFamily = FontFamily.Monospace, fontSize = 14.sp, lineHeight = 19.sp, softWrap = false,
            modifier = Modifier.weight(1f).horizontalScroll(rememberScrollState()).padding(start = 10.dp, top = 9.dp, bottom = 9.dp, end = 4.dp).testTag("code"),
        )
        IconButton(
            onClick = { clipboard.setText(AnnotatedString(text)); copied = true },
            modifier = Modifier.size(40.dp).testTag("code-copy"),
        ) {
            Icon(
                painterResource(if (copied) R.drawable.ic_selected else R.drawable.ic_copy),
                stringResource(if (copied) R.string.copied else R.string.copy_code),
                Modifier.size(18.dp), tint = look.ink.copy(alpha = 0.6f),
            )
        }
    }
}

/**
 * A table: its head in semibold, a hairline under each row, each column as
 * wide as its widest cell (a cell's words wrap past 240 sp) and aligned as
 * typed. Wider than the bubble, it scrolls sideways inside it.
 */
@Composable
private fun TableBlock(b: MdBlock, style: TextStyle, look: WordsLook) {
    val c = talkColours
    val columns = b.rows.maxOfOrNull { it.size } ?: return
    val density = LocalDensity.current
    val widest = with(density) { 240.sp.roundToPx() + 20.dp.roundToPx() }
    val cell = style.copy(fontSize = 14.sp, lineHeight = 19.sp)
    // The rows' feet, kept by the measuring for the lines drawn after it.
    val feet = remember(b) { ArrayList<Int>() }
    val line = c.line
    Box(Modifier.border(1.dp, line, RoundedCornerShape(8.dp)).clip(RoundedCornerShape(8.dp)).testTag("table")) {
        Layout(
            modifier = Modifier.horizontalScroll(rememberScrollState()).drawBehind {
                for (y in feet.dropLast(1)) drawLine(line, Offset(0f, y.toFloat()), Offset(size.width, y.toFloat()), 1.dp.toPx())
            },
            content = {
                b.rows.forEachIndexed { r, row ->
                    for (ci in 0 until columns) {
                        val align = when (b.aligns.getOrNull(ci)) {
                            MdAlign.Center -> TextAlign.Center
                            MdAlign.Right -> TextAlign.Right
                            MdAlign.Left -> TextAlign.Left
                            else -> TextAlign.Start
                        }
                        val words = linked(row.getOrElse(ci) { emptyList() }, look)
                        Text(
                            words.text, style = if (r == 0) cell.copy(fontWeight = FontWeight.SemiBold) else cell, textAlign = align,
                            modifier = Modifier.padding(horizontal = 10.dp, vertical = 7.dp),
                        )
                    }
                }
            },
        ) { measurables, _ ->
            val rows = measurables.size / columns
            val widths = IntArray(columns) { ci ->
                (0 until rows).maxOf { r -> minOf(measurables[r * columns + ci].maxIntrinsicWidth(Constraints.Infinity), widest) }
            }
            val placed = measurables.mapIndexed { i, m -> m.measure(Constraints.fixedWidth(widths[i % columns])) }
            val heights = IntArray(rows) { r -> (0 until columns).maxOf { ci -> placed[r * columns + ci].height } }
            feet.clear()
            var foot = 0
            for (h in heights) {
                foot += h
                feet += foot
            }
            layout(widths.sum(), heights.sum()) {
                var y = 0
                for (r in 0 until rows) {
                    var x = 0
                    for (ci in 0 until columns) {
                        placed[r * columns + ci].place(x, y)
                        x += widths[ci]
                    }
                    y += heights[r]
                }
            }
        }
    }
}
