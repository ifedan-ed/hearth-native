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
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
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
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.call.CallModel
import com.danvics.hearth.talk.model.Body
import com.danvics.hearth.talk.model.Message
import com.danvics.hearth.talk.model.Status
import com.danvics.hearth.talk.ui.FilePicture
import com.danvics.hearth.talk.ui.Ticks
import com.danvics.hearth.talk.ui.TalkColours
import com.danvics.hearth.talk.ui.clockText
import com.danvics.hearth.talk.ui.talkColours
import kotlin.math.roundToInt

/** The widest a bubble grows (docs/design.md: 300 dp on Android). */
private val MaxBubble = 300.dp
/** A photo standing alone. */
private val PhotoSide = 236.dp
/** A sticker or GIF standing alone. */
private val StickerSide = 160.dp
/** How far a bubble is pulled to start a reply. */
private val ReplyPull = 64.dp

/** What a bubble can ask of the chat. */
class BubbleActions(
    val onLongPress: (Message) -> Unit,
    val onReply: (Message) -> Unit,
    val onView: (Message) -> Unit,
    val onPlay: (Message) -> Unit,
    val onRetry: (Message) -> Unit,
    /** An emoji given (or taken back) on a message: a poll's vote. */
    val onReact: (Message, String) -> Unit,
    /** The file of a message's picture (a photo, a sticker). */
    val picture: suspend (Message) -> String?,
    /** A root's thread chip: open its thread. */
    val onThread: (Message) -> Unit = {},
    /** While selecting, a tap chooses or unchooses. */
    val onToggle: (Message) -> Unit = {},
)

/**
 * One message in the column (docs/design.md, Hearth Talk): own on the
 * accent's gradient at the end, others' on grey at the start; 20 dp
 * corners with 6 dp facing a neighbour of the same run; photos, stickers
 * and GIFs standing alone; the reaction chip over the foot. Pulled
 * towards the end it starts a reply; held, it opens its actions. A message
 * no member wrote (a bot's, a guest's) has its writer's name over its run;
 * a poll is a bubble of answers to vote on; a bot's refusal is in italics.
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
    val top = if (item.first) 12.dp else 3.dp
    // Selecting: the whole line is the target, its mark at the start, and
    // the bubble's own gestures (pull to reply, hold) rest.
    val selecting = selected != null
    Column(
        Modifier.fillMaxWidth()
            .then(if (selecting) Modifier.background(if (selected == true) c.soft else Color.Transparent).clickable { actions.onToggle(m) } else Modifier)
            .padding(top = top).padding(horizontal = 16.dp)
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
        val time = clockText(times(m.sentAtMs))
        val click = if (selecting) Modifier.clickable { actions.onToggle(m) } else Modifier.combinedClickable(
            onClick = { if (m.body is Body.Photo || m.body is Body.Sticker || m.body is Body.Gif || m.body is Body.Xkcd) actions.onView(m) else if (m.status is Status.Failed) actions.onRetry(m) },
            onLongClick = { actions.onLongPress(m) },
        )
        when (val b = m.body) {
            is Body.Photo -> {
                Picture(m, PhotoSide, RoundedCornerShape(20.dp), actions, click, meta = if (b.caption.isEmpty()) time else null)
                if (b.caption.isNotEmpty()) {
                    Spacer(Modifier.height(3.dp))
                    TextBubble(item, b.caption, time, actions, click, quoted = null, cornersAbove = true)
                }
            }
            is Body.Sticker -> Picture(m, StickerSide, RoundedCornerShape(0.dp), actions, click, meta = null, fit = true)
            is Body.Xkcd -> Picture(m, MaxBubble, RoundedCornerShape(12.dp), actions, click, meta = time, fit = true)
            is Body.Voice -> VoiceBubble(item, b, time, playing, actions, click)
            is Body.Poll -> PollBubble(item, b, time, actions)
            else -> TextBubble(item, textOf(b), time, actions, click, quoted = item.quoted, cornersAbove = false)
        }
        if (m.reactions.isNotEmpty()) Reactions(m, c)
        if (m.replies > 0) ThreadChip(m) { actions.onThread(m) }
    }
}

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
    is Body.Video -> b.caption.ifEmpty { stringResource(R.string.video) }
    is Body.File -> b.media.name
    is Body.Gif -> b.title.ifEmpty { stringResource(R.string.gif) }
    is Body.Card -> b.title
    is Body.Call -> stringResource(if (b.video) R.string.video_call else R.string.call)
    is Body.Notice -> b.text
    Body.Deleted -> stringResource(R.string.deleted)
    Body.Unreadable -> stringResource(R.string.unreadable)
    else -> ""
}

/**
 * The bubble's shape: 20 dp corners; the sender's side has 6 dp at the
 * foot (the bubble points at its sender) and at the head when a bubble of
 * the same run is above, so a run reads as one block.
 */
private fun shapeOf(own: Boolean, first: Boolean) = RoundedCornerShape(
    topStart = if (!own && !first) 6.dp else 20.dp,
    topEnd = if (own && !first) 6.dp else 20.dp,
    bottomStart = if (!own) 6.dp else 20.dp,
    bottomEnd = if (own) 6.dp else 20.dp,
)

@Composable
private fun TextBubble(
    item: ChatItem.Bubble, text: String, time: String, actions: BubbleActions, click: Modifier,
    quoted: Message?, cornersAbove: Boolean,
) {
    val m = item.message
    val c = talkColours
    val shape = shapeOf(m.own, item.first && !cornersAbove)
    val fill: Brush = if (m.own) c.own else SolidColor(c.other)
    val ink = if (m.own) c.ownText else c.otherText
    val italic = m.body is Body.Deleted || m.body is Body.Unreadable || m.refused
    // As wide as its widest line (Max): the quote above the text fills it.
    Column(
        Modifier.widthIn(max = MaxBubble).width(androidx.compose.foundation.layout.IntrinsicSize.Max)
            .clip(shape).background(fill).then(click).padding(horizontal = 14.dp, vertical = 9.dp),
    ) {
        m.replyTo?.let { q -> Quote(q.senderName, q.text, quoted, m.own, actions) }
        TextWithMeta(
            text = text,
            style = MaterialTheme.typography.bodyLarge.copy(
                color = ink, fontSize = 16.sp, lineHeight = 21.sp,
                fontStyle = if (italic) androidx.compose.ui.text.font.FontStyle.Italic else null,
            ),
        ) { Meta(m, time, c) }
    }
}

/**
 * A poll in its bubble: the question, then each answer as a row that votes
 * (its emoji given as a reaction, taken back on a second tap) with its
 * count, the person's own vote ticked; the time under them.
 */
@Composable
private fun PollBubble(item: ChatItem.Bubble, poll: Body.Poll, time: String, actions: BubbleActions) {
    val m = item.message
    val c = talkColours
    val ink = if (m.own) c.ownText else c.otherText
    Column(
        Modifier.widthIn(min = 220.dp, max = MaxBubble).clip(shapeOf(m.own, item.first))
            .background(if (m.own) c.own else SolidColor(c.other)).padding(horizontal = 14.dp, vertical = 9.dp)
            .testTag("poll:${m.key}"),
    ) {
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

/** The time and ticks at the end of a bubble's last line. */
@Composable
private fun Meta(m: Message, time: String, c: TalkColours, onMedia: Boolean = false) {
    val colour = when {
        onMedia -> Color.White
        m.own -> c.ownMeta
        else -> c.otherMeta
    }
    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.testTag("meta:${m.key}")) {
        if (m.edited) Text("✎ ", fontSize = 11.5.sp, color = colour)
        Text(time, fontSize = 11.5.sp, color = colour, letterSpacing = 0.sp)
        if (m.own) {
            Spacer(Modifier.width(3.dp))
            when (val s = m.status) {
                Status.Sending -> Icon(painterResource(R.drawable.ic_clock), null, Modifier.size(13.dp), tint = colour)
                is Status.Failed -> Icon(painterResource(R.drawable.ic_error), s.reason, Modifier.size(14.dp), tint = Color(0xFFFFB4AB))
                // Read in full white, sent at the meta's strength.
                Status.Read -> Ticks(s, if (onMedia || m.own) Color.White else c.accent)
                Status.Sent -> Ticks(s, colour)
            }
        }
    }
}

/**
 * Text with a trailer (the time and ticks) set at the end of its last line
 * when it fits there, else on a line of its own, as messaging apps do.
 */
@Composable
private fun TextWithMeta(text: String, style: androidx.compose.ui.text.TextStyle, meta: @Composable () -> Unit) {
    var layout: TextLayoutResult? = null
    val gap = with(LocalDensity.current) { 10.dp.roundToPx() }
    Layout(content = {
        Text(text, style = style, onTextLayout = { layout = it })
        meta()
    }) { measurables, constraints ->
        val t = measurables[0].measure(constraints)
        val mt = measurables[1].measure(constraints.copy(minWidth = 0, minHeight = 0))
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

/** A reply's quote at the top of its bubble, with the quoted photo's thumbnail. */
@Composable
private fun Quote(name: String, text: String, quoted: Message?, own: Boolean, actions: BubbleActions) {
    val c = talkColours
    Row(
        Modifier.fillMaxWidth().padding(bottom = 6.dp).clip(RoundedCornerShape(12.dp)).background(if (own) c.quoteOwn else c.quoteOther)
            .heightIn(min = 52.dp).testTag("quote"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.padding(start = 6.dp).width(3.dp).height(40.dp).background(if (own) Color.White else c.accent, RoundedCornerShape(3.dp)))
        Column(Modifier.weight(1f).padding(start = 8.dp, end = 10.dp, top = 6.dp, bottom = 7.dp)) {
            Text(name, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, color = if (own) Color.White else c.accent, maxLines = 1)
            Text(text, fontSize = 13.sp, color = (if (own) c.ownText else c.otherText).copy(alpha = 0.78f), maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        if (quoted != null && (quoted.body is Body.Photo || quoted.body is Body.Sticker)) {
            FilePicture("thumb-${quoted.key}", 44.dp, Modifier.padding(4.dp).size(44.dp).clip(RoundedCornerShape(8.dp)), { actions.picture(quoted) })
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
        else -> 1 to 1
    }
    // A photo keeps a square box (the mockups' 236 dp); a comic its own
    // proportions within the bubble's width.
    val height = if (fit && m.body is Body.Xkcd && w > 0) side * (h.toFloat() / w).coerceIn(0.3f, 2f) else side
    Box(Modifier.size(side, height).clip(shape).then(click).testTag("picture:${m.key}")) {
        FilePicture(
            "pic-${m.key}", side, Modifier.size(side, height),
            { actions.picture(m) },
            contentScale = if (fit) androidx.compose.ui.layout.ContentScale.Fit else androidx.compose.ui.layout.ContentScale.Crop,
            placeholder = { if (!fit) Box(Modifier.size(side, height).background(c.other)) },
        )
        if (meta != null) {
            Box(Modifier.align(Alignment.BottomEnd).padding(10.dp).background(Color.Black.copy(alpha = 0.32f), RoundedCornerShape(11.dp)).padding(horizontal = 8.dp, vertical = 4.dp)) {
                Meta(m, meta, c, onMedia = true)
            }
        }
    }
}

/** A voice note: the play button, the waveform (filling as it plays), the length, the time. */
@Composable
private fun VoiceBubble(item: ChatItem.Bubble, b: Body.Voice, time: String, playing: Pair<String, Float>?, actions: BubbleActions, click: Modifier) {
    val m = item.message
    val c = talkColours
    val shape = shapeOf(m.own, item.first)
    val progress = if (playing?.first == m.key) playing.second else 0f
    Row(
        Modifier.clip(shape).background(if (m.own) c.own else SolidColor(c.other)).then(click)
            .padding(start = 8.dp, end = 14.dp, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Box(
            Modifier.size(36.dp).clip(CircleShape).background(if (m.own) Color.White else c.accentFill)
                .combinedClickable(onClick = { actions.onPlay(m) }).testTag("play:${m.key}"),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                painterResource(if (playing?.first == m.key) R.drawable.ic_pause else R.drawable.ic_play),
                stringResource(if (playing?.first == m.key) R.string.pause else R.string.play),
                Modifier.size(20.dp), tint = if (m.own) c.accentFill else Color.White,
            )
        }
        Waveform(b.waveform, progress, if (m.own) Color.White.copy(alpha = 0.45f) else c.wave, if (m.own) Color.White else c.wavePlayed)
        Text(CallModel.duration(b.durationMs / 1000), fontSize = 12.sp, color = if (m.own) c.ownMeta else c.otherMeta)
        Meta(m, time, c)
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
private fun Reactions(m: Message, c: TalkColours) {
    Row(
        Modifier.offset(y = (-8).dp).padding(start = if (m.own) 0.dp else 12.dp, end = if (m.own) 12.dp else 0.dp),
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
