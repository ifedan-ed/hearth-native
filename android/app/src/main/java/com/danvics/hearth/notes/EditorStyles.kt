package com.danvics.hearth.notes

import androidx.compose.foundation.text.input.OutputTransformation
import androidx.compose.foundation.text.input.TextFieldBuffer
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.State
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.sp
import com.danvics.hearth.core.NoteLineKind
import com.danvics.hearth.ui.hearthColours

/**
 * The page's type, as Apple Notes sets a note (Material's sizes are for
 * screens of controls; a note reads a step larger): the title, three
 * heading sizes, body text, monostyled code, and how marks look. One
 * place, so the list's rows, the editor and the sharing text agree.
 */
@Immutable
data class PageType(
    val title: TextStyle,
    val h1: TextStyle,
    val h2: TextStyle,
    val h3: TextStyle,
    val body: TextStyle,
    val mono: TextStyle,
    /** A link's colour. */
    val link: Color,
    /** A ticked item's text, an opaque line's. */
    val muted: Color,
    /** Code's and monostyled lines' fill. */
    val codeFill: Color,
    /** A highlight behind text. */
    val highlight: Color,
) {
    /** The style of a line of [kind] at heading [level]. */
    fun of(kind: NoteLineKind, level: Int): TextStyle = when (kind) {
        NoteLineKind.HEADING -> when (level) {
            1 -> h1
            2 -> h2
            else -> h3
        }
        NoteLineKind.CODE, NoteLineKind.MARKDOWN -> mono
        else -> body
    }
}

/** The page's type in the theme in use. */
@Composable
fun pageType(): PageType {
    val text = MaterialTheme.colorScheme.onSurface
    // Text centred in its line's height (not Material's proportional
    // placement), so a bullet, number or checkbox centred on the line sits
    // on the text's middle.
    fun t(size: Int, line: Int, weight: FontWeight = FontWeight.Normal, family: FontFamily = FontFamily.Default) =
        TextStyle(
            fontSize = size.sp, lineHeight = line.sp, fontWeight = weight, fontFamily = family, color = text,
            lineHeightStyle = LineHeightStyle(LineHeightStyle.Alignment.Center, LineHeightStyle.Trim.None),
        )
    val dark = androidx.compose.foundation.isSystemInDarkTheme()
    return PageType(
        title = t(28, 36, FontWeight.Bold),
        h1 = t(24, 32, FontWeight.Bold),
        h2 = t(20, 28, FontWeight.SemiBold),
        h3 = t(17, 24, FontWeight.SemiBold),
        body = t(17, 25),
        mono = t(15, 22, family = FontFamily.Monospace),
        link = MaterialTheme.colorScheme.primary,
        muted = MaterialTheme.colorScheme.onSurfaceVariant,
        codeFill = hearthColours.fill,
        // The web's highlighter yellow, softened for each theme.
        highlight = if (dark) Color(0x66B38F00) else Color(0x66FFD400),
    )
}

/** A span's look: bold, italic, underline, strike, code, highlight, link. */
fun Marks.spanStyle(type: PageType): SpanStyle? {
    if (this == Marks.NONE) return null
    val decorations = buildList {
        if (underline || link.isNotEmpty()) add(TextDecoration.Underline)
        if (strike) add(TextDecoration.LineThrough)
    }
    return SpanStyle(
        fontWeight = if (bold) FontWeight.Bold else null,
        fontStyle = if (italic) FontStyle.Italic else null,
        textDecoration = if (decorations.isEmpty()) null else TextDecoration.combine(decorations),
        fontFamily = if (code) FontFamily.Monospace else null,
        background = when {
            highlight -> type.highlight
            code -> type.codeFill
            else -> Color.Unspecified
        },
        color = if (link.isNotEmpty()) type.link else Color.Unspecified,
    )
}

/**
 * Draws a line's marks over its field's text (the field itself holds
 * plain text: the marks live in the page model, so the IME never carries
 * them). [styled] is read when the field draws, so a mark changed with no
 * text changed is drawn again; a frame whose text has moved past the
 * model's (between the IME's edit and the model's update) draws plain.
 */
class MarksOutput(private val styled: State<StyledText>, private val type: PageType) : OutputTransformation {
    override fun TextFieldBuffer.transformOutput() {
        val s = styled.value
        if (s.text.length != length || s.text != asCharSequence().toString()) return
        var at = 0
        for (span in s.spans) {
            span.marks.spanStyle(type)?.let { addStyle(it, at, at + span.len) }
            at += span.len
        }
    }

    override fun equals(other: Any?) = other is MarksOutput && other.styled === styled && other.type == type

    override fun hashCode() = System.identityHashCode(styled) * 31 + type.hashCode()
}
