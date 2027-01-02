package com.danvics.hearth.talk.chat

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Outline
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.call.CallModel
import com.danvics.hearth.talk.model.Body
import com.danvics.hearth.talk.model.Link
import com.danvics.hearth.talk.model.MdBlock
import com.danvics.hearth.talk.model.Message
import com.danvics.hearth.talk.model.Status
import com.danvics.hearth.talk.model.plainBlocks
import com.danvics.hearth.talk.ui.Avatar
import com.danvics.hearth.talk.ui.FilePicture
import com.danvics.hearth.talk.ui.Pictures
import com.danvics.hearth.talk.ui.LocalTone
import com.danvics.hearth.talk.ui.Ticks
import com.danvics.hearth.talk.ui.TalkColours
import com.danvics.hearth.talk.ui.clockText
import com.danvics.hearth.talk.ui.talkColours
import kotlin.math.roundToInt

/**
 * The widest a bubble grows: four fifths of the column (docs/design.md,
 * Hearth Talk, "Bubbles"). The chat sets it from its own width.
 */
val LocalBubbleMax = compositionLocalOf { 300.dp }

/** A bubble's corners. */
private val BubbleRadius = 18.dp
/** How far a tail reaches past its bubble's side: the gutter every bubble
 *  keeps at its sender's side, so those with and without a tail line up. */
private val TailWidth = 6.dp
/** How far up the bubble's side its tail starts. */
private val TailHeight = 12.dp
/** A sender's picture beside their run, in a group. */
private val AvatarSide = 30.dp
/** A photo standing alone. */
private val PhotoSide = 236.dp
/** A sticker or GIF standing alone. */
private val StickerSide = 160.dp
/** How far a bubble is pulled to start a reply. */
private val ReplyPull = 64.dp

/**
 * A bubble's outline: a rounded rectangle and, for the last bubble of a
 * run ([tail]), a small tail at the foot of its sender's side ([own]: the
 * end; others': the start): the side's edge curves out to a point level
 * with the bubble's foot. The outline's box holds the gutter at that side
 * whether or not the tail is drawn in it.
 */
private class BubbleShape(private val own: Boolean, private val tail: Boolean) : Shape {
    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density): Outline {
        val gutter = with(density) { TailWidth.toPx() }
        val up = with(density) { TailHeight.toPx() }
        // Drawn with the tail at the right; mirrored when it is at the left.
        val right = own == (layoutDirection == LayoutDirection.Ltr)
        fun x(v: Float) = if (right) v else size.width - v
        val edge = size.width - gutter
        val r = minOf(with(density) { BubbleRadius.toPx() }, size.height / 2, edge / 2)
        // No tail: a rounded rectangle beside the gutter, which is drawn
        // as one (no path to fill).
        if (!tail) {
            val left = if (right) 0f else gutter
            return Outline.Rounded(androidx.compose.ui.geometry.RoundRect(left, 0f, left + edge, size.height, androidx.compose.ui.geometry.CornerRadius(r)))
        }
        // A quarter circle as one curve: the control points this far along.
        val k = r * 0.5523f
        val h = size.height
        val p = Path().apply {
            moveTo(x(r), 0f)
            lineTo(x(edge - r), 0f)
            cubicTo(x(edge - r + k), 0f, x(edge), r - k, x(edge), r)
            if (tail) {
                lineTo(x(edge), maxOf(r, h - up))
                cubicTo(x(edge), h - up / 3, x(edge + gutter / 3), h, x(edge + gutter), h)
            } else {
                lineTo(x(edge), h - r)
                cubicTo(x(edge), h - r + k, x(edge - r + k), h, x(edge - r), h)
            }
            lineTo(x(r), h)
            cubicTo(x(r - k), h, x(0f), h - r + k, x(0f), h - r)
            lineTo(x(0f), r)
            cubicTo(x(0f), r - k, x(r - k), 0f, x(r), 0f)
            close()
        }
        return Outline.Generic(p)
    }

    override fun equals(other: Any?) = other is BubbleShape && other.own == own && other.tail == tail
    override fun hashCode() = (if (own) 2 else 0) + (if (tail) 1 else 0)
}

/** What a bubble can ask of the chat. */
class BubbleActions(
    /** A message held; its [ChatItem.Bubble] brings its links. */
    val onLongPress: (ChatItem.Bubble) -> Unit,
    val onReply: (Message) -> Unit,
    val onView: (Message) -> Unit,
    /** A file (or a video) opened by the app that views its kind. */
    val onOpen: (Message) -> Unit,
    val onPlay: (Message) -> Unit,
    val onRetry: (Message) -> Unit,
    /** An emoji given (or taken back) on a message: a poll's vote. */
    val onReact: (Message, String) -> Unit,
    /** The file of a message's picture (a photo, a sticker), once it is
     *  here; null when there is none to come. */
    val picture: suspend (Message) -> String?,
    /** A root's thread chip: open its thread. */
    val onThread: (Message) -> Unit = {},
    /** While selecting, a tap chooses or unchooses. */
    val onToggle: (Message) -> Unit = {},
    /** A link in a message's words was tapped. */
    val onLink: (Link) -> Unit = {},
    /** A voice note's Transcribe (on this device). */
    val onTranscribe: (Message) -> Unit = {},
    /** The file of a message's link preview picture. */
    val previewPicture: suspend (Message) -> String? = { null },
)

/**
 * Voice notes' words as the chat holds them now (a CompositionLocal, so a
 * voice note's bubble redraws when its words come): the words by key,
 * those being recognised, and whether Transcribe is offered for a message.
 */
class VoiceWords(
    val words: Map<String, String>,
    val transcribing: Set<String>,
    val offered: (Message) -> Boolean,
    /** Played on this device (an unplayed note shows the accent's dot). */
    val played: (Message) -> Boolean,
)

val LocalVoiceWords = androidx.compose.runtime.compositionLocalOf { VoiceWords(emptyMap(), emptySet(), { false }, { true }) }

/**
 * One message in the column (docs/design.md, Hearth Talk, "Bubbles"):
 * one's own at the end in a tint of the accent, others' at the start on
 * the surface colour; as wide as its words need, up to four fifths of the
 * column; the last bubble of a run with a small tail; the time and one's
 * ticks inside, at the end of the last line. In a group a member's name
 * stands at the head of their run and their picture beside its last
 * bubble. The words are drawn from the core's Markdown blocks
 * (Markdown.kt). Photos, stickers and GIFs stand alone; a reply's quote
 * sits at the bubble's top; a link to something in Hearth is a card; a
 * call is a compact bubble; the reaction chip is over the foot. Pulled
 * towards the end it starts a reply; held, it opens its actions. A message
 * no member wrote (a bot's, a guest's) has its writer's name over its run;
 * a poll is a bubble of answers to vote on; a bot's refusal is in italics.
 *
 * An Encrypted room's messages and a Standard room's are the same Message
 * by the time they are here: one set of composables draws both.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun BubbleItem(
    item: ChatItem.Bubble,
    playing: Pair<String, Float>?,
    actions: BubbleActions,
    times: (Long) -> java.time.LocalTime,
    /** While selecting: whether this one is chosen (null: not selecting). */
    selected: Boolean? = null,
) {
    val m = item.message
    val c = talkColours
    val pullPx = with(LocalDensity.current) { ReplyPull.toPx() }
    var pull by remember { mutableFloatStateOf(0f) }
    // A run's bubbles sit tight; a new run stands off.
    val top = if (item.first) 8.dp else 2.dp
    // Selecting: the whole line is the target, its mark at the start, and
    // the bubble's own gestures (pull to reply, hold) rest.
    val selecting = selected != null
    Column(
        Modifier.fillMaxWidth()
            .then(if (selecting) Modifier.background(if (selected == true) c.soft else Color.Transparent).clickable { actions.onToggle(m) } else Modifier)
            .padding(top = top).padding(horizontal = 8.dp)
            .then(
                if (selecting) Modifier
                else Modifier.pointerInput(m.key) {
                    detectHorizontalDragGestures(
                        onDragEnd = { if (pull >= pullPx) actions.onReply(m); pull = 0f },
                        onDragCancel = { pull = 0f },
                    ) { _, dx -> pull = (pull + dx).coerceIn(0f, pullPx * 1.3f) }
                },
            )
            .offset { IntOffset(pull.roundToInt(), 0) }
            .testTag("msg:${m.key}"),
        horizontalAlignment = if (m.own) Alignment.End else Alignment.Start,
    ) {
        // No member wrote it: whose it is (the server's, a guest's).
        if (item.first && !m.own && m.senderId <= 0 && m.senderName.isNotEmpty()) {
            com.danvics.hearth.talk.ui.WriterLine(m, Modifier.padding(start = 14.dp, bottom = 3.dp))
        }
        if (selecting) {
            Icon(
                painterResource(if (selected == true) R.drawable.ic_selected else R.drawable.ic_unselected),
                stringResource(if (selected == true) R.string.selected_one else R.string.select),
                Modifier.align(Alignment.Start).padding(bottom = 2.dp).size(22.dp).testTag("select:${m.key}"),
                tint = if (selected == true) c.accent else c.outline,
            )
        }
        Row(verticalAlignment = Alignment.Bottom) {
            if (item.group && !m.own) {
                // The senders' pictures' column: a picture beside the last
                // bubble of each run, room kept beside the others.
                Box(Modifier.width(AvatarSide).height(if (item.showsAvatar) AvatarSide else 0.dp).testTag("avatar:${m.key}")) {
                    if (item.showsAvatar) Avatar(m.senderName, AvatarSide, null, { null })
                }
                Spacer(Modifier.width(6.dp))
            }
            Column(horizontalAlignment = if (m.own) Alignment.End else Alignment.Start) {
                BubbleBody(item, playing, actions, clockText(times(m.sentAtMs)), selecting)
            }
        }
        // Under the bubble, clear of the pictures' column.
        val inset = if (item.group && !m.own) AvatarSide + 6.dp else 0.dp
        if (m.reactions.isNotEmpty()) Reactions(m, c, inset)
        if (m.replies > 0) Box(Modifier.padding(start = inset)) { ThreadChip(m) { actions.onThread(m) } }
    }
}

/** What the message holds, drawn. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun BubbleBody(item: ChatItem.Bubble, playing: Pair<String, Float>?, actions: BubbleActions, time: String, selecting: Boolean) {
    val m = item.message
    // No ripple: it would fill the bubble's box, tail's gutter and all,
    // rather than its shape; the hold opens the menu at once.
    val click = if (selecting) Modifier.clickable { actions.onToggle(m) } else Modifier.combinedClickable(
        interactionSource = null, indication = null,
        onClick = { if (opensAsFile(m) && m.status !is Status.Failed) actions.onOpen(m) else if (m.body is Body.Photo || m.body is Body.Sticker || m.body is Body.Gif || m.body is Body.Xkcd) actions.onView(m) else if (m.status is Status.Failed) actions.onRetry(m) },
        onLongClick = { actions.onLongPress(item) },
    )
    if (opensAsFile(m)) {
        // Its name (a video's kind), then the words sent with it.
        val named = when (val b = m.body) {
            is Body.File -> b.media.name
            is Body.Photo -> b.media.name.ifEmpty { stringResource(R.string.photo) }
            else -> stringResource(R.string.video)
        }
        return TextBubble(item, plainBlocks(named) + item.blocks, time, actions, click, quoted = true, selecting = selecting)
    }
    when (val b = m.body) {
        is Body.Photo -> {
            Picture(m, PhotoSide, RoundedCornerShape(BubbleRadius), actions, click, meta = if (b.caption.isEmpty()) time else null)
            if (b.caption.isNotEmpty()) {
                Spacer(Modifier.height(2.dp))
                TextBubble(item, item.blocks, time, actions, click, quoted = false, selecting = selecting)
            }
        }
        is Body.Sticker, is Body.Gif -> Picture(m, StickerSide, RoundedCornerShape(0.dp), actions, click, meta = null, fit = true)
        is Body.Xkcd -> Picture(m, LocalBubbleMax.current, RoundedCornerShape(12.dp), actions, click, meta = time, fit = true)
        is Body.Voice -> VoiceBubble(item, b, time, playing, actions, click)
        is Body.Poll -> PollBubble(item, b, time, actions)
        is Body.Card -> CardBubble(item, b, time, actions, click, selecting)
        is Body.Call -> CallBubble(item, b, time, actions, click)
        is Body.Text -> TextBubble(item, item.blocks, time, actions, click, quoted = true, selecting = selecting)
        else -> TextBubble(item, plainBlocks(textOf(b)), time, actions, click, quoted = true, selecting = selecting)
    }
}

/** Whether a message is a file to open: a file, a video, or a picture
 *  this phone could not draw. */
fun opensAsFile(m: Message): Boolean =
    m.body is Body.File || m.body is Body.Video || m.body is Body.Photo && m.key in Pictures.undrawn

/** Under a root: how many replies its thread has (and unread), opening it. */
@Composable
private fun ThreadChip(m: Message, onOpen: () -> Unit) {
    val c = talkColours
    Row(
        Modifier.padding(top = 4.dp).clip(RoundedCornerShape(14.dp)).clickable(onClick = onOpen)
            .padding(horizontal = 8.dp, vertical = 4.dp).testTag("thread:${m.key}"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(painterResource(R.drawable.ic_thread), null, Modifier.size(16.dp), tint = c.accent)
        Spacer(Modifier.width(6.dp))
        Text(
            pluralStringResource(R.plurals.replies, m.replies, m.replies),
            fontSize = 13.sp, fontWeight = FontWeight.SemiBold, color = c.accent,
        )
        if (m.threadUnread > 0) {
            Spacer(Modifier.width(6.dp))
            Box(Modifier.size(8.dp).clip(CircleShape).background(c.accent))
        }
    }
}

/** The words a message shows when it is not a picture or a voice note. */
@Composable
private fun textOf(b: Body): String = when (b) {
    is Body.Text -> b.text
    is Body.Gif -> b.title.ifEmpty { stringResource(R.string.gif) }
    is Body.Card -> b.title
    is Body.Call -> stringResource(if (b.video) R.string.video_call else R.string.call)
    is Body.Notice -> b.text
    Body.Deleted -> stringResource(R.string.deleted)
    Body.Waiting -> stringResource(R.string.waiting_message)
    Body.Unreadable -> stringResource(R.string.unreadable)
    else -> ""
}

/** A member's name's colour at the head of their run: their initials' own. */
@Composable
private fun nameColour(name: String): Color = talkColours.tones[Math.floorMod(LocalTone.current(name), talkColours.tones.size)].second

/**
 * The bubble around [content]: its tint, the tail at the run's foot, in a
 * group the sender's name at the run's head, the quote of a reply at its
 * top ([quoted]). As wide as its widest line (IntrinsicSize.Max when
 * something in it fills the width: the quote and the rest follow the
 * words).
 */
@Composable
private fun Bubble(
    item: ChatItem.Bubble, actions: BubbleActions, click: Modifier, tag: String,
    padding: PaddingValues = PaddingValues(horizontal = 12.dp, vertical = 7.dp),
    minWidth: Dp = 0.dp, quoted: Boolean = true, content: @Composable ColumnScope.() -> Unit,
) {
    val m = item.message
    val c = talkColours
    // Words alone (no quote, code, table, rule or card to stretch to the
    // words' width) wrap to their own width without asking the children
    // their intrinsic widths first: that asking lays every line out twice,
    // the cost of each bubble coming into view.
    val wordsOnly = m.replyTo == null && m.body is Body.Text && item.blocks.isNotEmpty() && item.blocks.all { it.endsInWords }
    Column(
        Modifier.widthIn(min = minWidth, max = LocalBubbleMax.current).then(if (wordsOnly) Modifier else Modifier.width(IntrinsicSize.Max))
            // Filled, not clipped: a clip to a path is drawn through a
            // layer of its own for every bubble on screen, every frame.
            .background(if (m.own) c.own else c.other, BubbleShape(m.own, item.last)).then(click)
            // The tail's gutter, then the bubble's own padding.
            .padding(start = if (m.own) 0.dp else TailWidth, end = if (m.own) TailWidth else 0.dp).padding(padding).testTag(tag),
    ) {
        if (item.showsName) {
            Text(
                m.senderName, fontSize = 13.5.sp, fontWeight = FontWeight.SemiBold, color = nameColour(m.senderName), maxLines = 1,
                overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(bottom = 2.dp).testTag("sender:${m.key}"),
            )
        }
        m.forwardedFrom?.let { from ->
            Text(
                stringResource(R.string.forwarded_from, from), fontSize = 13.5.sp, color = if (m.own) c.ownMark else c.accent, maxLines = 1,
                overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(bottom = 2.dp).testTag("forwarded:${m.key}"),
            )
        }
        if (quoted) m.replyTo?.let { q -> Quote(q.senderName, q.text, item.quoted, m.own, actions) }
        content()
    }
}

/** How a bubble's words are drawn: its ink, its links, its code's wash. */
@Composable
private fun lookOf(m: Message, italic: Boolean): WordsLook {
    val c = talkColours
    return WordsLook(
        ink = if (m.own) c.ownText else c.otherText,
        link = if (m.own) SpanStyle(color = c.ownText, textDecoration = TextDecoration.Underline) else SpanStyle(color = c.accent),
        code = if (m.own) c.quoteOwn else c.quoteOther,
        bar = (if (m.own) c.ownMark else c.accent).copy(alpha = 0.7f),
        italic = italic,
    )
}

/** A bubble of words: the message's Markdown [blocks] with the time at their end. */
@Composable
private fun TextBubble(
    item: ChatItem.Bubble, blocks: List<MdBlock>, time: String, actions: BubbleActions, click: Modifier, quoted: Boolean, selecting: Boolean,
) {
    val m = item.message
    val c = talkColours
    val italic = m.body is Body.Deleted || m.body is Body.Waiting || m.body is Body.Unreadable || m.refused
    Bubble(item, actions, click, "bubble:${m.key}", quoted = quoted) {
        // Links take their own taps (selecting, the whole line chooses).
        // The text then holds the bubble's other gestures too, as a
        // touch on it never reaches the bubble: held, the message's
        // actions; tapped beside a link, a failed message sent again.
        val touch = if (selecting) null else TextTouch(
            onLink = actions.onLink,
            onTap = { if (m.status is Status.Failed) actions.onRetry(m) else if (opensAsFile(m)) actions.onOpen(m) },
            onLongPress = { actions.onLongPress(item) },
        )
        MessageBlocks(blocks, MaterialTheme.typography.bodyLarge.copy(fontSize = 16.sp, lineHeight = 21.sp), lookOf(m, italic), touch) { Meta(m, time, c) }
        m.preview?.let { LinkCardView(m, it, actions) }
    }
}

/**
 * A link's card inside its bubble, as a quote is drawn: a bar, the
 * site's name, the title, the description and the page's picture, as the
 * sender's device read them; a tap opens the link.
 */
@Composable
private fun LinkCardView(m: Message, card: com.danvics.hearth.talk.model.LinkCard, actions: BubbleActions) {
    val c = talkColours
    val mark = if (m.own) c.ownMark else c.accent
    Row(
        Modifier.padding(top = 6.dp).fillMaxWidth().height(IntrinsicSize.Min).clip(RoundedCornerShape(8.dp))
            .background(if (m.own) c.quoteOwn else c.quoteOther)
            .clickable { actions.onLink(Link(card.url, card.url, card.url)) }.testTag("linkcard:${m.key}"),
    ) {
        Box(Modifier.width(3.dp).fillMaxHeight().background(mark))
        Column(Modifier.padding(8.dp)) {
            if (card.site.isNotEmpty()) Text(card.site, color = mark, fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
            if (card.title.isNotEmpty()) Text(card.title, color = if (m.own) c.ownText else c.otherText, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, maxLines = 2)
            if (card.text.isNotEmpty()) Text(card.text, color = if (m.own) c.ownText else c.otherText, fontSize = 14.sp, maxLines = 3)
            if (card.hasPicture) {
                // One's own is on Hearth once it is sent: asked for again then.
                androidx.compose.runtime.key(m.seq > 0) {
                    FilePicture(
                        "preview-${m.key}", 240.dp, Modifier.padding(top = 4.dp).fillMaxWidth().height(130.dp).clip(RoundedCornerShape(8.dp)),
                        { actions.previewPicture(m) },
                    )
                }
            }
        }
    }
}

/**
 * A poll in its bubble: the question, then each answer as a row that votes
 * (its emoji given as a reaction, taken back on a second tap) with its
 * count, the person's own vote ticked; the time under them.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun PollBubble(item: ChatItem.Bubble, poll: Body.Poll, time: String, actions: BubbleActions) {
    val m = item.message
    val c = talkColours
    val ink = if (m.own) c.ownText else c.otherText
    Bubble(item, actions, Modifier, "poll:${m.key}", minWidth = 220.dp) {
        Text(poll.question, fontSize = 16.sp, fontWeight = FontWeight.SemiBold, color = ink)
        poll.options.forEachIndexed { i, o ->
            Row(
                Modifier.fillMaxWidth().heightIn(min = 44.dp).clip(RoundedCornerShape(10.dp))
                    .then(if (o.emoji.isEmpty()) Modifier else Modifier.combinedClickable(onClick = { actions.onReact(m, o.emoji) }))
                    .testTag("poll-option:$i"),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(
                    painterResource(if (o.mine) R.drawable.ic_selected else R.drawable.ic_unselected), null,
                    Modifier.size(20.dp), tint = if (o.mine) c.accent else ink.copy(alpha = 0.5f),
                )
                Spacer(Modifier.width(8.dp))
                Text(o.text, fontSize = 16.sp, color = ink, modifier = Modifier.weight(1f))
                Text(o.votes.toString(), fontSize = 14.sp, color = ink.copy(alpha = 0.6f), modifier = Modifier.testTag("poll-votes:$i"))
            }
        }
        Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.CenterEnd) { Meta(m, time, c) }
    }
}

/**
 * A link to something in Hearth (a file, a note, a document), drawn as a
 * preview card inside the bubble: what it is in the accent, its title, a
 * line or two more, its kind's picture at the end; the time under it. A
 * tap opens it (Links: Hearth's app when it is installed).
 */
@Composable
private fun CardBubble(item: ChatItem.Bubble, card: Body.Card, time: String, actions: BubbleActions, click: Modifier, selecting: Boolean) {
    val m = item.message
    val c = talkColours
    val ink = if (m.own) c.ownText else c.otherText
    val mark = if (m.own) c.ownMark else c.accent
    val wash = mark.copy(alpha = 0.12f)
    Bubble(item, actions, click, "bubble:${m.key}", padding = PaddingValues(6.dp), minWidth = 220.dp) {
        Row(
            Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(wash)
                .then(if (selecting) Modifier else Modifier.clickable { actions.onLink(Link(card.url, card.url, card.title)) })
                .startBar(mark).padding(start = 11.dp, end = 8.dp, top = 7.dp, bottom = 7.dp).testTag("card"),
        ) {
            Column(Modifier.weight(1f)) {
                Text(cardName(card.kind), fontSize = 12.sp, fontWeight = FontWeight.SemiBold, color = mark, maxLines = 1)
                Text(card.title, fontSize = 14.sp, lineHeight = 19.sp, fontWeight = FontWeight.SemiBold, color = ink, maxLines = 2, overflow = TextOverflow.Ellipsis)
                if (card.sub.isNotEmpty()) {
                    Text(card.sub, fontSize = 14.sp, lineHeight = 19.sp, color = ink.copy(alpha = 0.78f), maxLines = 2, overflow = TextOverflow.Ellipsis)
                }
            }
            Spacer(Modifier.width(10.dp))
            Box(Modifier.size(44.dp).background(wash, RoundedCornerShape(8.dp)), contentAlignment = Alignment.Center) {
                Icon(painterResource(cardIcon(card.kind)), null, Modifier.size(22.dp), tint = mark)
            }
        }
        Box(Modifier.fillMaxWidth().padding(top = 3.dp, end = 6.dp), contentAlignment = Alignment.CenterEnd) { Meta(m, time, c) }
    }
}

/** A bar in [colour] down the start edge (a quote's, a card's). */
private fun Modifier.startBar(colour: Color): Modifier = drawBehind {
    val w = 3.dp.toPx()
    drawRect(colour, Offset(if (layoutDirection == LayoutDirection.Ltr) 0f else size.width - w, 0f), Size(w, size.height))
}

/** What a card is, as Hearth names its places. */
@Composable
private fun cardName(kind: String): String = stringResource(
    when (kind) {
        "file" -> R.string.card_file
        "folder" -> R.string.card_folder
        "note" -> R.string.card_note
        "document" -> R.string.card_document
        else -> R.string.card_hearth
    },
)

private fun cardIcon(kind: String): Int = when (kind) {
    "folder" -> R.drawable.ic_folder
    "file", "document", "note" -> R.drawable.ic_document
    else -> R.drawable.ic_link
}

/** A call's line as a compact bubble: a phone or a camera in a round of
 *  the accent, the kind of call, and the time under it. */
@Composable
private fun CallBubble(item: ChatItem.Bubble, call: Body.Call, time: String, actions: BubbleActions, click: Modifier) {
    val m = item.message
    val c = talkColours
    Bubble(item, actions, click, "call:${m.key}", padding = PaddingValues(start = 8.dp, top = 7.dp, end = 12.dp, bottom = 7.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(36.dp).background(c.accentFill, CircleShape), contentAlignment = Alignment.Center) {
                Icon(painterResource(if (call.video) R.drawable.ic_video else R.drawable.ic_call), null, Modifier.size(18.dp), tint = c.onAccentFill)
            }
            Spacer(Modifier.width(10.dp))
            Column {
                Text(
                    stringResource(if (call.video) R.string.video_call else R.string.call), fontSize = 16.sp, fontWeight = FontWeight.SemiBold,
                    color = if (m.own) c.ownText else c.otherText,
                )
                Meta(m, time, c)
            }
        }
    }
}

/** The time and ticks of a bubble. */
@Composable
private fun Meta(m: Message, time: String, c: TalkColours, onMedia: Boolean = false) {
    val colour = when {
        onMedia -> Color.White
        m.own -> c.ownMeta
        else -> c.otherMeta
    }
    // The ticks drawn say nothing to a screen reader: the row says Sent or
    // Read itself (and the live check reads it).
    val status = when (m.status) {
        Status.Read -> stringResource(R.string.status_read)
        Status.Sent -> stringResource(R.string.status_sent)
        else -> null
    }
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier.testTag("meta:${m.key}").semantics { if (m.own && status != null) stateDescription = status },
    ) {
        if (m.edited) Text("✎ ", fontSize = 11.5.sp, color = colour)
        Text(time, fontSize = 11.5.sp, color = colour, letterSpacing = 0.sp)
        if (m.own) {
            Spacer(Modifier.width(3.dp))
            when (val s = m.status) {
                Status.Sending -> Icon(painterResource(R.drawable.ic_clock), null, Modifier.size(13.dp), tint = colour)
                is Status.Failed -> Icon(painterResource(R.drawable.ic_error), s.reason, Modifier.size(14.dp), tint = if (onMedia) Color(0xFFFFB4AB) else MaterialTheme.colorScheme.error)
                // Read in the bubble's mark, sent at the meta's strength.
                Status.Read -> Ticks(s, if (onMedia) Color.White else c.ownMark)
                Status.Sent -> Ticks(s, colour)
            }
        }
    }
}

/** A reply's quote at the top of its bubble: a bar in the accent at its
 *  start edge, the name, one line of the quoted words, and the quoted
 *  photo's thumbnail. */
@Composable
private fun Quote(name: String, text: String, quoted: Message?, own: Boolean, actions: BubbleActions) {
    val c = talkColours
    val mark = if (own) c.ownMark else c.accent
    Row(
        // A wash of the bar's own colour, so the quote reads as part of the bubble.
        Modifier.fillMaxWidth().padding(bottom = 5.dp).clip(RoundedCornerShape(7.dp)).background(mark.copy(alpha = 0.12f))
            .startBar(mark).testTag("quote"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f).padding(start = 10.dp, end = 8.dp, top = 4.dp, bottom = 5.dp)) {
            Text(name, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, color = mark, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(text, fontSize = 13.sp, color = (if (own) c.ownText else c.otherText).copy(alpha = 0.78f), maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        if (quoted != null && (quoted.body is Body.Photo && !opensAsFile(quoted) || quoted.body is Body.Sticker)) {
            FilePicture("thumb-${quoted.key}", 36.dp, Modifier.padding(4.dp).size(36.dp).clip(RoundedCornerShape(5.dp)), { actions.picture(quoted) })
        }
    }
}

/** A photo, sticker or comic standing alone; [meta] on a dark chip over it. */
@Composable
private fun Picture(m: Message, side: Dp, shape: RoundedCornerShape, actions: BubbleActions, click: Modifier, meta: String?, fit: Boolean = false) {
    val c = talkColours
    val (w, h) = when (val b = m.body) {
        is Body.Photo -> b.media.width to b.media.height
        is Body.Sticker -> b.media.width to b.media.height
        is Body.Xkcd -> b.media.width to b.media.height
        is Body.Gif -> b.width to b.height
        else -> 1 to 1
    }
    // A photo keeps a square box (236 dp); a comic its own proportions
    // within the bubble's width.
    val height = when {
        fit && m.body is Body.Xkcd && w > 0 -> side * (h.toFloat() / w).coerceIn(0.3f, 2f)
        m.body is Body.Gif && w > 0 -> side * (h.toFloat() / w).coerceIn(0.4f, 1.6f)
        else -> side
    }
    // In line with the bubbles: the tail's gutter at the sender's side.
    Box(
        Modifier.padding(start = if (m.own) 0.dp else TailWidth, end = if (m.own) TailWidth else 0.dp)
            .size(side, height).clip(shape).then(click).testTag("picture:${m.key}"),
    ) {
        // One's own just sent is read from Hearth, which has it only once
        // it is sent: asked for again then (the first answer was none). A
        // GIF is GIPHY's, there from the start.
        androidx.compose.runtime.key(m.seq > 0 || m.body is Body.Gif) {
            if (m.body is Body.Sticker || m.body is Body.Gif) {
                // Stickers and GIFs may move: they play while on the screen.
                com.danvics.hearth.talk.ui.MovingPicture("pic-${m.key}", Modifier.size(side, height), { actions.picture(m) }, fill = !fit)
            } else {
                FilePicture(
                    "pic-${m.key}", side, Modifier.size(side, height),
                    { actions.picture(m) },
                    contentScale = if (fit) androidx.compose.ui.layout.ContentScale.Fit else androidx.compose.ui.layout.ContentScale.Crop,
                    onUndrawn = { Pictures.undrawn[m.key] = Unit },
                    placeholder = { if (!fit) Box(Modifier.size(side, height).background(c.other)) },
                )
            }
        }
        if (meta != null) {
            Box(Modifier.align(Alignment.BottomEnd).padding(8.dp).background(Color.Black.copy(alpha = 0.32f), RoundedCornerShape(11.dp)).padding(horizontal = 8.dp, vertical = 4.dp)) {
                Meta(m, meta, c, onMedia = true)
            }
        }
    }
}

/** A voice note: the play button, the waveform (filling as it plays), the length, the time. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun VoiceBubble(item: ChatItem.Bubble, b: Body.Voice, time: String, playing: Pair<String, Float>?, actions: BubbleActions, click: Modifier) {
    val m = item.message
    val c = talkColours
    val progress = if (playing?.first == m.key) playing.second else 0f
    Bubble(item, actions, click, "voice:${m.key}", padding = PaddingValues(start = 7.dp, end = 12.dp, top = 7.dp, bottom = 7.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Box(
                Modifier.size(36.dp).clip(CircleShape).background(c.accentFill)
                    .combinedClickable(onClick = { actions.onPlay(m) }).testTag("play:${m.key}"),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    painterResource(if (playing?.first == m.key) R.drawable.ic_pause else R.drawable.ic_play),
                    stringResource(if (playing?.first == m.key) R.string.pause else R.string.play),
                    Modifier.size(20.dp), tint = c.onAccentFill,
                )
            }
            Waveform(b.waveform, progress, if (m.own) c.waveOwn else c.wave, if (m.own) c.ownMark else c.wavePlayed)
            Text(CallModel.duration(b.durationMs / 1000), fontSize = 12.sp, color = if (m.own) c.ownMeta else c.otherMeta)
            val voice = LocalVoiceWords.current
            if (!voice.played(m)) Box(Modifier.size(7.dp).clip(CircleShape).background(c.accent).testTag("unplayed:${m.key}"))
            if (m.key in voice.transcribing) {
                androidx.compose.material3.CircularProgressIndicator(Modifier.size(18.dp).testTag("transcribing:${m.key}"), strokeWidth = 2.dp)
            } else if (voice.offered(m)) {
                // Transcribe: the words recognised on this device.
                Box(
                    Modifier.size(30.dp).clip(RoundedCornerShape(8.dp)).background((if (m.own) c.ownText else c.accent).copy(alpha = 0.16f))
                        .clickable { actions.onTranscribe(m) }.testTag("transcribe:${m.key}"),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(painterResource(R.drawable.ic_text_words), stringResource(R.string.transcribe), Modifier.size(18.dp),
                        tint = if (m.own) c.ownText else c.accent)
                }
            }
            Meta(m, time, c)
        }
        LocalVoiceWords.current.words[m.key]?.let { words ->
            Box(Modifier.padding(top = 6.dp).fillMaxWidth().height(0.5.dp).background(if (m.own) c.ownMeta else c.line))
            Text(
                words.ifEmpty { stringResource(R.string.no_words) }, fontSize = 15.sp, color = if (m.own) c.ownText else c.otherText,
                fontStyle = if (words.isEmpty()) androidx.compose.ui.text.font.FontStyle.Italic else null,
                modifier = Modifier.padding(top = 6.dp).testTag("transcript:${m.key}"),
            )
        }
    }
}

/** 24 bars of the note's 48 levels, played ones in [on]. */
@Composable
private fun Waveform(levels: List<Int>, progress: Float, off: Color, on: Color) {
    val bars = 24
    Canvas(Modifier.size(width = (bars * 5 - 2).dp, height = 26.dp)) {
        val w = 3.dp.toPx()
        val step = 5.dp.toPx()
        for (i in 0 until bars) {
            val v = levels.getOrElse(i * levels.size / bars.coerceAtLeast(1)) { 0 } / 255f
            val h = (size.height * v).coerceAtLeast(w)
            drawRoundRect(
                if (i.toFloat() / bars < progress) on else off,
                topLeft = Offset(i * step, (size.height - h) / 2), size = Size(w, h), cornerRadius = CornerRadius(w / 2),
            )
        }
    }
}

/** The reaction chips over the bubble's foot. */
@Composable
private fun Reactions(m: Message, c: TalkColours, inset: Dp) {
    Row(
        Modifier.offset(y = (-8).dp).padding(start = if (m.own) 0.dp else inset + 14.dp, end = if (m.own) 14.dp else 0.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        for (r in m.reactions) {
            Box(
                Modifier.shadow(1.dp, RoundedCornerShape(14.dp)).background(c.reactionRing, RoundedCornerShape(14.dp)).padding(2.dp)
                    .background(c.reaction, RoundedCornerShape(12.dp)).heightIn(min = 24.dp).padding(horizontal = 6.dp)
                    .testTag("reaction:${m.key}:${r.emoji}"),
                contentAlignment = Alignment.Center,
            ) {
                Text(if (r.count > 1) "${r.emoji} ${r.count}" else r.emoji, fontSize = 15.sp, color = c.text)
            }
        }
    }
}
