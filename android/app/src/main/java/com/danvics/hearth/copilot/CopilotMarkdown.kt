package com.danvics.hearth.copilot

import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withLink
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import com.danvics.hearth.core.MdBlock
import com.danvics.hearth.core.MdKind
import com.danvics.hearth.core.MdSpan
import com.danvics.hearth.ui.hearthColours

/** What a tap in an answer's text does: a citation's number, or a link. */
class MdActions(val onCite: (Int) -> Unit, val onLink: (String) -> Unit)

/** The colours of citation chips and code, from the theme in use. */
private class MdColours(val chip: Color, val chipText: Color, val code: Color, val link: Color)

@Composable
private fun mdColours() = MdColours(
    chip = MaterialTheme.colorScheme.secondaryContainer,
    chipText = MaterialTheme.colorScheme.onSecondaryContainer,
    code = hearthColours.fill,
    link = MaterialTheme.colorScheme.primary,
)

/**
 * An answer's Markdown, as the core parsed it ([MdBlock]): paragraphs,
 * headings, list items with their markers and depth, quotes with a bar,
 * code in a soft box that scrolls sideways, rules and tables. Citations
 * are small chips in the text that open their source.
 *
 * The whole answer is one selection: a long press selects a word, a drag
 * (or the handles) extends it across its blocks, and the system's menu
 * copies it; links and chips still open with a tap.
 */
@Composable
fun MdBlocks(blocks: List<MdBlock>, actions: MdActions, modifier: Modifier = Modifier) {
    val colours = mdColours()
    SelectionContainer(modifier) {
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            blocks.forEach { b -> MdBlockView(b, actions, colours) }
        }
    }
}

@Composable
private fun MdBlockView(b: MdBlock, actions: MdActions, colours: MdColours) {
    val indent = (b.depth.toInt().coerceAtLeast(1) - 1) * 18
    val quoteBar = MaterialTheme.colorScheme.outlineVariant
    val quoted = if (b.quote) {
        Modifier.drawBehind { drawLine(quoteBar, Offset(0f, 0f), Offset(0f, size.height), strokeWidth = 3.dp.toPx()) }.padding(start = 12.dp)
    } else {
        Modifier
    }
    val body = MaterialTheme.typography.bodyLarge
    when (val k = b.kind) {
        is MdKind.Paragraph -> Text(annotated(b.spans, actions, colours), quoted.padding(start = (if (b.depth > 0u) indent + 22 else 0).dp), style = body)
        is MdKind.Heading -> Text(
            annotated(b.spans, actions, colours), quoted,
            style = when (k.level.toInt()) {
                1 -> MaterialTheme.typography.headlineSmall
                2 -> MaterialTheme.typography.titleLarge
                else -> MaterialTheme.typography.titleMedium
            },
        )
        is MdKind.Item -> Row(quoted.padding(start = indent.dp)) {
            val marker = when {
                k.checked == true -> "☑"
                k.checked == false -> "☐"
                k.number != null -> "${k.number}."
                else -> if (b.depth.toInt() % 2 == 1) "•" else "◦"
            }
            Text(marker, Modifier.widthIn(min = 22.dp), style = body)
            Text(annotated(b.spans, actions, colours), style = body)
        }
        is MdKind.Code -> Text(
            b.spans.joinToString("") { it.text },
            Modifier.fillMaxWidth().background(colours.code, RoundedCornerShape(12.dp)).horizontalScroll(rememberScrollState()).padding(12.dp),
            style = MaterialTheme.typography.bodyMedium.copy(fontFamily = FontFamily.Monospace),
            softWrap = false,
        )
        is MdKind.Rule -> HorizontalDivider(Modifier.padding(vertical = 4.dp))
        is MdKind.Table -> MdTable(b, actions, colours)
    }
}

/** A table: the header row bold, the columns as wide as their widest
 *  cell (up to a limit), scrolled sideways when wider than the screen. */
@Composable
private fun MdTable(b: MdBlock, actions: MdActions, colours: MdColours) {
    val columns = b.rows.maxOfOrNull { it.cells.size } ?: 0
    // Each column's width from its longest cell, in characters.
    val widths = (0 until columns).map { c ->
        val longest = b.rows.maxOfOrNull { r -> r.cells.getOrNull(c)?.spans?.sumOf { it.text.length } ?: 0 } ?: 0
        (longest * 9 + 24).coerceIn(64, 260)
    }
    val edge = MaterialTheme.colorScheme.outlineVariant
    Column(Modifier.horizontalScroll(rememberScrollState())) {
        b.rows.forEachIndexed { i, row ->
            Row(Modifier.height(IntrinsicSize.Min)) {
                for (c in 0 until columns) {
                    val spans = row.cells.getOrNull(c)?.spans.orEmpty()
                    Text(
                        annotated(spans, actions, colours), Modifier.width(widths[c].dp).padding(horizontal = 8.dp, vertical = 6.dp),
                        style = MaterialTheme.typography.bodyMedium.copy(fontWeight = if (i == 0) FontWeight.SemiBold else null),
                    )
                }
            }
            HorizontalDivider(Modifier.width(widths.sum().dp), color = edge)
        }
    }
}

/** The spans as styled text: bold, italic, code, struck, links, and
 *  citation chips (a tap opens the source). */
private fun annotated(spans: List<MdSpan>, actions: MdActions, colours: MdColours): AnnotatedString = buildAnnotatedString {
    for (s in spans) {
        if (s.cite > 0u) {
            val n = s.cite.toInt()
            append(' ')
            withLink(LinkAnnotation.Clickable("cite-$n") { actions.onCite(n) }) {
                withStyle(SpanStyle(background = colours.chip, color = colours.chipText, fontSize = 0.75.em, fontWeight = FontWeight.Medium)) {
                    append(" $n ")
                }
            }
            continue
        }
        val style = SpanStyle(
            fontWeight = if (s.bold) FontWeight.SemiBold else null,
            fontStyle = if (s.italic) FontStyle.Italic else null,
            fontFamily = if (s.code) FontFamily.Monospace else null,
            background = if (s.code) colours.code else Color.Unspecified,
            textDecoration = if (s.strike) TextDecoration.LineThrough else null,
        )
        if (s.link.isNotEmpty()) {
            withLink(LinkAnnotation.Clickable("link", TextLinkStyles(SpanStyle(color = colours.link, textDecoration = TextDecoration.Underline))) { actions.onLink(s.link) }) {
                withStyle(style) { append(s.text) }
            }
        } else {
            withStyle(style) { append(s.text) }
        }
    }
}
