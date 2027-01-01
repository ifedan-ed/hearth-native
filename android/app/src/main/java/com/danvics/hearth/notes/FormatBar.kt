package com.danvics.hearth.notes

import com.danvics.hearth.shared.R as SharedR
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle as ComposeTextStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.core.NoteLineKind
import com.danvics.hearth.ui.hearthColours

/** What the format bar acts on: the line holding the caret and its
 *  selection (none when the caret is in the title or a cell). */
data class Target(val key: Long, val start: Int, val end: Int)

/**
 * The bar over the keyboard (Apple Notes' floating bar): Aa opens the
 * format panel above it; then a checklist, a table, an attachment and a
 * drawing. It floats with a hairline edge, as Hearth's other floating
 * bars do.
 */
@Composable
fun FormatBar(
    formatOpen: Boolean,
    onFormat: () -> Unit,
    onChecklist: () -> Unit,
    onTable: () -> Unit,
    onAttach: () -> Unit,
    onDraw: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Surface(
        modifier.fillMaxWidth().height(52.dp).testTag("format-bar"),
        shape = CircleShape,
        color = MaterialTheme.colorScheme.background,
        border = BorderStroke(1.dp, hearthColours.edge),
    ) {
        Row(Modifier.padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceEvenly) {
            BarButton(R.drawable.ic_text_format, R.string.format, "bar-format", on = formatOpen, onClick = onFormat)
            BarButton(R.drawable.ic_checklist, R.string.checklist, "bar-checklist", onClick = onChecklist)
            BarButton(R.drawable.ic_table, R.string.table, "bar-table", onClick = onTable)
            BarButton(R.drawable.ic_attach, R.string.attach, "bar-attach", onClick = onAttach)
            BarButton(R.drawable.ic_draw, R.string.draw, "bar-draw", onClick = onDraw)
        }
    }
}

@Composable
private fun BarButton(icon: Int, label: Int, tag: String, on: Boolean = false, onClick: () -> Unit) {
    val text = stringResource(label)
    Box(
        Modifier
            .size(44.dp)
            .background(if (on) hearthColours.fillStrong else androidx.compose.ui.graphics.Color.Transparent, CircleShape)
            .clip(CircleShape)
            .clickable(role = Role.Button, onClick = onClick)
            .semantics { contentDescription = text; selected = on }
            .testTag(tag),
        contentAlignment = Alignment.Center,
    ) {
        Icon(painterResource(icon), null, Modifier.size(24.dp), tint = MaterialTheme.colorScheme.onSurface)
    }
}

/**
 * The format panel (Apple Notes' Aa): the text styles, each written in
 * its own style; bold, italic, underline and strikethrough; the lists,
 * indent and outdent, and quote. Buttons never take the focus, so the
 * keyboard stays up and each change shows at once in the line. [line]
 * is the target's line as drawn (passed in, so a change to it redraws the
 * panel's choices).
 */
@Composable
fun FormatPanel(model: PageModel, target: Target?, line: Line?, type: PageType, modifier: Modifier = Modifier) {
    val context = androidx.compose.ui.platform.LocalContext.current
    // The link the caret is in, or the selection's first character's.
    val link = if (target == null || line == null) "" else line.styled.marksAt(if (target.end > target.start) target.start else (target.start - 1).coerceAtLeast(0)).link
    var linking by androidx.compose.runtime.saveable.rememberSaveable { androidx.compose.runtime.mutableStateOf(false) }
    if (linking && target != null) {
        LinkDialog(initial = link, onDone = { url -> model.setLink(target.key, target.start, target.end, url); linking = false }, onDismiss = { linking = false })
    }
    Surface(
        modifier.fillMaxWidth().testTag("format-panel"),
        shape = RoundedCornerShape(24.dp),
        color = MaterialTheme.colorScheme.background,
        border = BorderStroke(1.dp, hearthColours.edge),
    ) {
        Column(Modifier.verticalScroll(rememberScrollState()).padding(12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                val now = line?.let { model.styleOf(it.key) }
                StyleChip(R.string.style_title, type.h1, now == TextStyle.Title, "style-title") { target?.let { model.setStyle(it.key, TextStyle.Title) } }
                StyleChip(R.string.style_heading, type.h2, now == TextStyle.Heading, "style-heading") { target?.let { model.setStyle(it.key, TextStyle.Heading) } }
                StyleChip(R.string.style_subheading, type.h3, now == TextStyle.Subheading, "style-subheading") { target?.let { model.setStyle(it.key, TextStyle.Subheading) } }
                StyleChip(R.string.style_body, type.body, now == TextStyle.Body, "style-body") { target?.let { model.setStyle(it.key, TextStyle.Body) } }
                StyleChip(R.string.style_mono, type.mono, now == TextStyle.Mono, "style-mono") { target?.let { model.setStyle(it.key, TextStyle.Mono) } }
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Segment(Modifier.weight(1f)) {
                    for ((mark, icon, label) in MARKS) {
                        val on = target != null && model.markOn(target.key, target.start, target.end, mark)
                        PanelButton(icon, label, on, "mark-${mark.name.lowercase()}", Modifier.weight(1f)) {
                            target?.let { model.toggleMark(it.key, it.start, it.end, mark) }
                        }
                    }
                    // A link over the selection (asked for in a dialog).
                    PanelButton(R.drawable.ic_link, R.string.link, link.isNotEmpty(), "mark-link", Modifier.weight(1f)) {
                        if (target != null && target.end > target.start) linking = true
                    }
                }
            }
            // The caret in a link: its address, a tap opens it.
            if (link.isNotEmpty()) {
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 40.dp).clip(RoundedCornerShape(12.dp)).background(hearthColours.fill)
                        .clickable { openLink(context, link) }.padding(horizontal = 12.dp).testTag("open-link"),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(painterResource(R.drawable.ic_link), null, Modifier.size(18.dp), tint = MaterialTheme.colorScheme.primary)
                    Text(link, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.primary, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(start = 8.dp))
                }
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Segment(Modifier.weight(1f)) {
                    PanelButton(R.drawable.ic_list_bullet, R.string.bulleted_list, line?.kind == NoteLineKind.BULLET, "list-bullet", Modifier.weight(1f)) {
                        target?.let { model.toggleList(it.key, NoteLineKind.BULLET) }
                    }
                    PanelButton(R.drawable.ic_list_number, R.string.numbered_list, line?.kind == NoteLineKind.NUMBERED, "list-number", Modifier.weight(1f)) {
                        target?.let { model.toggleList(it.key, NoteLineKind.NUMBERED) }
                    }
                    PanelButton(R.drawable.ic_quote, R.string.quote, (line?.quote ?: 0) > 0, "quote", Modifier.weight(1f)) {
                        target?.let { model.toggleQuote(it.key) }
                    }
                }
                Segment(Modifier.weight(0.7f)) {
                    PanelButton(R.drawable.ic_outdent, R.string.outdent, false, "outdent", Modifier.weight(1f)) { target?.let { model.indent(it.key, -1) } }
                    PanelButton(R.drawable.ic_indent, R.string.indent, false, "indent", Modifier.weight(1f)) { target?.let { model.indent(it.key, 1) } }
                }
            }
        }
    }
}

/** The marks the panel offers, with their icons and names. */
private val MARKS = listOf(
    Triple(Mark.Bold, R.drawable.ic_bold, R.string.bold),
    Triple(Mark.Italic, R.drawable.ic_italic, R.string.italic),
    Triple(Mark.Underline, R.drawable.ic_underline, R.string.underline),
    Triple(Mark.Strike, R.drawable.ic_strike, R.string.strikethrough),
)

/** A text style's chip, its name written in that style. */
@Composable
private fun StyleChip(label: Int, style: ComposeTextStyle, on: Boolean, tag: String, onClick: () -> Unit) {
    Box(
        Modifier
            .heightIn(min = 44.dp)
            .clip(RoundedCornerShape(12.dp))
            .background(if (on) MaterialTheme.colorScheme.primaryContainer else hearthColours.fill)
            .clickable(role = Role.RadioButton, onClick = onClick)
            .semantics { selected = on }
            .padding(horizontal = 14.dp)
            .testTag(tag),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            stringResource(label), maxLines = 1, overflow = TextOverflow.Ellipsis,
            style = style.copy(color = if (on) MaterialTheme.colorScheme.onPrimaryContainer else MaterialTheme.colorScheme.onSurface, lineHeight = style.fontSize),
        )
    }
}

/** A group of buttons in one soft rounded box, as Apple's panel joins them. */
@Composable
private fun Segment(modifier: Modifier, content: @Composable androidx.compose.foundation.layout.RowScope.() -> Unit) {
    Row(modifier.height(44.dp).clip(RoundedCornerShape(12.dp)).background(hearthColours.fill), verticalAlignment = Alignment.CenterVertically, content = content)
}

@Composable
private fun PanelButton(icon: Int, label: Int, on: Boolean, tag: String, modifier: Modifier, onClick: () -> Unit) {
    val text = stringResource(label)
    Box(
        modifier
            .height(44.dp)
            .background(if (on) MaterialTheme.colorScheme.primaryContainer else androidx.compose.ui.graphics.Color.Transparent)
            .clickable(role = Role.Button, onClick = onClick)
            .semantics { contentDescription = text; selected = on }
            .testTag(tag),
        contentAlignment = Alignment.Center,
    ) {
        Icon(painterResource(icon), null, Modifier.size(22.dp), tint = if (on) MaterialTheme.colorScheme.onPrimaryContainer else MaterialTheme.colorScheme.onSurface)
    }
}

/** The width of the editor's column on a wide screen (a page reads best
 *  at a measure, as Apple Notes centres it on an iPad in landscape). */
internal val PAGE_MAX = 720.dp

/** Opens [url] in the app for it (the browser for a web address). */
private fun openLink(context: android.content.Context, url: String) {
    val uri = android.net.Uri.parse(if (url.contains("://") || url.startsWith("mailto:")) url else "https://$url")
    try {
        context.startActivity(android.content.Intent(android.content.Intent.ACTION_VIEW, uri))
    } catch (e: android.content.ActivityNotFoundException) {
        // Nothing on the device opens it.
    }
}

/** The address of a link over the selection; an empty one removes it. */
@Composable
private fun LinkDialog(initial: String, onDone: (String) -> Unit, onDismiss: () -> Unit) {
    val state = androidx.compose.foundation.text.input.rememberTextFieldState(initial)
    androidx.compose.material3.AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.link)) },
        text = {
            androidx.compose.material3.OutlinedTextField(
                state = state,
                label = { Text(stringResource(R.string.address)) },
                lineLimits = androidx.compose.foundation.text.input.TextFieldLineLimits.SingleLine,
                modifier = Modifier.fillMaxWidth().testTag("link-field"),
            )
        },
        confirmButton = {
            androidx.compose.material3.TextButton(onClick = { onDone(state.text.toString().trim()) }, modifier = Modifier.testTag("link-ok")) { Text(stringResource(R.string.save)) }
        },
        dismissButton = { androidx.compose.material3.TextButton(onClick = onDismiss) { Text(stringResource(SharedR.string.cancel)) } },
    )
}
