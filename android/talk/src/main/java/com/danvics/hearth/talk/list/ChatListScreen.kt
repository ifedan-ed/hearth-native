package com.danvics.hearth.talk.list

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.AnchoredDraggableState
import androidx.compose.foundation.gestures.DraggableAnchors
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.anchoredDraggable
import androidx.compose.foundation.gestures.animateTo
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.focusTarget
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.model.Kind
import com.danvics.hearth.talk.model.Room
import com.danvics.hearth.talk.model.RoomKind
import com.danvics.hearth.talk.model.Status
import com.danvics.hearth.talk.chat.DeleteDialog
import com.danvics.hearth.talk.chat.SheetRow
import com.danvics.hearth.talk.ui.Avatar
import com.danvics.hearth.talk.ui.Badge
import com.danvics.hearth.talk.ui.Ticks
import com.danvics.hearth.talk.ui.talkColours
import com.danvics.hearth.talk.ui.whenText
import kotlinx.coroutines.launch
import kotlin.math.roundToInt

/**
 * The chat list (docs/design.md, Hearth Talk; the B mockups): the search
 * field with the account's photo, the large title, the pinned chats as a
 * row of photos, then every other chat. A row swipes towards the end for
 * Read and towards the start for Pin and Mute; held (a row or a pinned
 * photo), it opens the chat's sheet: Pin, Mute, Read and, for a group,
 * Leave.
 */
@Composable
fun ChatListScreen(
    model: ChatListModel,
    accountName: String,
    accountPicture: (suspend () -> String?)?,
    pictures: Pictures,
    selected: Long?,
    onOpen: (Room) -> Unit,
    onAccount: () -> Unit,
    contentPadding: PaddingValues,
) {
    val ui by model.ui.collectAsState()
    var holding by remember { mutableStateOf<Room?>(null) }
    var leaving by remember { mutableStateOf<Room?>(null) }
    var deleting by remember { mutableStateOf<Room?>(null) }
    val context = androidx.compose.ui.platform.LocalContext.current
    val notDone = { why: String -> com.danvics.hearth.talk.model.sayNotDone(context, why) }
    // The screen itself takes the focus the window hands out when the app
    // starts. Without it the first thing that can be focused got it: the
    // search field, so Talk opened with the keyboard up over its list, the
    // New chat button and the places' bar hidden behind it (found by the
    // live walk on every start with a kept session).
    Box(Modifier.fillMaxSize().background(talkColours.page).focusTarget()) {
        LazyColumn(
            Modifier.fillMaxSize().testTag("chat-list"),
            contentPadding = PaddingValues(top = 0.dp, bottom = contentPadding.calculateBottomPadding() + 96.dp),
        ) {
            item(key = "top") {
                Column(Modifier.statusBarsPadding()) {
                    SearchField(ui.query, model::search, accountName, accountPicture, onAccount)
                    if (!ui.searching) {
                        Text(
                            stringResource(R.string.chats), fontSize = 28.sp, lineHeight = 36.sp, color = talkColours.text,
                            modifier = Modifier.padding(start = 24.dp, top = 16.dp, bottom = 12.dp),
                        )
                    }
                }
            }
            if (!ui.searching && ui.pinned.isNotEmpty()) {
                item(key = "pinned") { PinnedRow(ui.pinned, pictures, onOpen) { holding = it } }
            }
            if (ui.rows.isEmpty() && ui.pinned.isEmpty()) {
                item(key = "empty") {
                    Text(
                        stringResource(if (ui.searching) R.string.no_results else R.string.no_chats),
                        color = talkColours.muted, modifier = Modifier.fillMaxWidth().padding(top = 48.dp),
                        textAlign = androidx.compose.ui.text.style.TextAlign.Center,
                    )
                }
            }
            items(ui.rows, key = { it.room.id }) { row ->
                SwipeRow(row.room, model, notDone) {
                    RoomRowView(row, pictures, selected == row.room.id, onHold = { holding = row.room }) { onOpen(row.room) }
                }
            }
        }
    }
    holding?.let { room ->
        RoomSheet(
            room,
            onDismiss = { holding = null },
            onPin = { model.togglePin(room, notDone); holding = null },
            onMute = { model.toggleMute(room, notDone); holding = null },
            onRead = { model.markRead(room); holding = null },
            onLeave = { leaving = room; holding = null },
            onDelete = { deleting = room; holding = null },
        )
    }
    deleting?.let { room ->
        DeleteDialog(
            stringResource(R.string.delete_chat, room.name), everyone = room.owner, onDismiss = { deleting = null },
        ) { all ->
            deleting = null
            model.deleteChat(room, all, notDone)
        }
    }
    leaving?.let { room ->
        androidx.compose.material3.AlertDialog(
            onDismissRequest = { leaving = null },
            title = { Text(stringResource(R.string.leave_group, room.name)) },
            confirmButton = {
                androidx.compose.material3.TextButton(onClick = { model.leave(room, notDone); leaving = null }, modifier = Modifier.testTag("leave-confirm")) {
                    Text(stringResource(R.string.leave), color = MaterialTheme.colorScheme.error)
                }
            },
            dismissButton = {
                androidx.compose.material3.TextButton(onClick = { leaving = null }) { Text(stringResource(R.string.cancel)) }
            },
        )
    }
}

/** A held chat's sheet: Pin or Unpin, Mute or Unmute, Read (when unread),
 *  Leave for a group, and Delete chat. */
@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
@Composable
private fun RoomSheet(room: Room, onDismiss: () -> Unit, onPin: () -> Unit, onMute: () -> Unit, onRead: () -> Unit, onLeave: () -> Unit, onDelete: () -> Unit) {
    val c = talkColours
    androidx.compose.material3.ModalBottomSheet(onDismissRequest = onDismiss, containerColor = c.low) {
        Column(Modifier.fillMaxWidth().padding(bottom = 16.dp).testTag("room-actions")) {
            Text(
                room.name, style = MaterialTheme.typography.titleMedium, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis,
                modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
            )
            SheetRow(if (room.pinned) R.drawable.ic_pin_off else R.drawable.ic_pin, if (room.pinned) R.string.unpin else R.string.pin, "room-pin", onClick = onPin)
            SheetRow(if (room.muted) R.drawable.ic_unmute else R.drawable.ic_mute, if (room.muted) R.string.unmute else R.string.mute, "room-mute", onClick = onMute)
            if (room.unread > 0) SheetRow(R.drawable.ic_mark_read, R.string.mark_read, "room-read", onClick = onRead)
            if (room.kind == com.danvics.hearth.talk.model.RoomKind.Group) {
                SheetRow(R.drawable.ic_logout, R.string.leave, "room-leave", danger = true, onClick = onLeave)
            }
            SheetRow(R.drawable.ic_delete, R.string.delete, "room-delete", danger = true, onClick = onDelete)
        }
    }
}

/** How the screens get a chat's photo: the service's picture() (cached). */
fun interface Pictures {
    suspend fun of(room: Room): String?
}

/** The cache key of [room]'s photo, or null when it has none. */
fun pictureKey(room: Room): String? = if (room.picture > 0) "room-${room.id}-${room.picture}" else null

@Composable
private fun SearchField(query: String, onQuery: (String) -> Unit, accountName: String, accountPicture: (suspend () -> String?)?, onAccount: () -> Unit) {
    val c = talkColours
    Row(
        Modifier.padding(start = 16.dp, end = 16.dp, top = 8.dp).fillMaxWidth().height(56.dp)
            .background(c.high, RoundedCornerShape(28.dp)).padding(start = 16.dp, end = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(painterResource(R.drawable.ic_search), null, Modifier.size(24.dp), tint = c.muted)
        Spacer(Modifier.width(14.dp))
        Box(Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
            if (query.isEmpty()) Text(stringResource(R.string.search_chats), color = c.muted, fontSize = 16.sp)
            BasicTextField(
                query, onQuery, singleLine = true,
                textStyle = MaterialTheme.typography.bodyLarge.copy(color = c.text),
                cursorBrush = SolidColor(c.accent),
                modifier = Modifier.fillMaxWidth().testTag("search"),
            )
        }
        if (query.isNotEmpty()) {
            IconButton(onClick = { onQuery("") }) { Icon(painterResource(R.drawable.ic_close), stringResource(R.string.close), tint = c.muted) }
        }
        Box(Modifier.size(32.dp).clip(CircleShape).clickable(onClick = onAccount).testTag("account")) {
            Avatar(accountName, 32.dp, accountPicture?.let { "account" }, { accountPicture?.invoke() })
        }
    }
}

/** The pinned chats: large photos with the first name under each and the
 *  unread count on the photo's shoulder. */
@Composable
@OptIn(ExperimentalFoundationApi::class)
private fun PinnedRow(rows: List<RoomRow>, pictures: Pictures, onOpen: (Room) -> Unit, onHold: (Room) -> Unit) {
    val c = talkColours
    val spread = rows.size <= 3
    LazyRow(
        Modifier.fillMaxWidth().padding(top = 4.dp, bottom = 20.dp),
        contentPadding = PaddingValues(horizontal = 12.dp),
        horizontalArrangement = if (spread) Arrangement.SpaceAround else Arrangement.spacedBy(4.dp),
    ) {
        items(rows, key = { "pin-${it.room.id}" }) { row ->
            val r = row.room
            // The photo is what is tapped, and its ripple stays inside its
            // circle; nothing is drawn behind the tile at rest.
            Column(
                Modifier.width(if (spread) 120.dp else 100.dp).testTag("pinned:${r.name}"),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Box(Modifier.size(100.dp, 84.dp)) {
                    Avatar(
                        r.name, 84.dp, pictureKey(r), { pictures.of(r) },
                        Modifier.align(Alignment.Center).clip(CircleShape).combinedClickable(onClick = { onOpen(r) }, onLongClick = { onHold(r) }),
                    )
                    if (r.unread > 0) {
                        Badge(
                            r.unread, r.muted,
                            Modifier.align(Alignment.TopEnd).offset(x = (-6).dp, y = (-2).dp)
                                .background(c.page, RoundedCornerShape(14.dp)).padding(3.dp),
                        )
                    }
                }
                Spacer(Modifier.height(8.dp))
                Text(
                    row.shortName, fontSize = 13.sp, fontWeight = FontWeight.Medium, letterSpacing = 0.2.sp, color = c.text,
                    maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

/** A row's tag for tests and tools: "row:<name>"; of two direct chats with
 *  one person, the Encrypted one's is "row:<name>:encrypted" (the Standard
 *  one keeps the plain name). */
internal fun rowTag(r: Room): String = if (r.twin && !r.standard) "row:${r.name}:encrypted" else "row:${r.name}"

/** One chat's row: photo, name, time, the last message, unread or muted. */
@Composable
@OptIn(ExperimentalFoundationApi::class)
private fun RoomRowView(row: RoomRow, pictures: Pictures, selected: Boolean, onHold: () -> Unit, onClick: () -> Unit) {
    val c = talkColours
    val r = row.room
    Row(
        Modifier.fillMaxWidth().heightIn(min = 88.dp)
            .background(if (selected) c.indicator else c.page)
            .combinedClickable(onClick = onClick, onLongClick = onHold).padding(horizontal = 20.dp, vertical = 10.dp).testTag(rowTag(r)),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Avatar(r.name, 56.dp, pictureKey(r), { pictures.of(r) })
        Spacer(Modifier.width(16.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(5.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                // The name, and the kind's mark after it: a Standard
                // room's always; an Encrypted one's when the person also
                // has a Standard chat with one (told apart, as on the web).
                Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        r.name, fontSize = 17.sp, fontWeight = FontWeight.SemiBold, color = c.text,
                        maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false),
                    )
                    if (r.standard) {
                        Spacer(Modifier.width(6.dp))
                        com.danvics.hearth.talk.ui.StandardMark(modifier = Modifier.testTag("standard:${r.name}"))
                    } else if (r.twin) {
                        Spacer(Modifier.width(6.dp))
                        com.danvics.hearth.talk.ui.EncryptedMark(modifier = Modifier.testTag("encrypted:${r.name}"))
                    }
                }
                row.time?.let {
                    Spacer(Modifier.width(8.dp))
                    Text(whenText(it), fontSize = 12.5.sp, letterSpacing = 0.2.sp, color = if (r.unread > 0) c.accent else c.muted)
                }
            }
            Row(verticalAlignment = Alignment.Top) {
                PreviewLine(r, Modifier.weight(1f))
                if (r.muted) {
                    Spacer(Modifier.width(6.dp))
                    Icon(painterResource(R.drawable.ic_mute), stringResource(R.string.muted), Modifier.size(18.dp), tint = c.outline)
                }
                if (r.unread > 0) {
                    Spacer(Modifier.width(6.dp))
                    Badge(r.unread, r.muted)
                }
            }
        }
    }
}

/** The last message in two muted lines: "typing…" in the accent, the sender
 *  in a group, ticks for one's own, an icon for a voice note, sticker or file. */
@Composable
private fun PreviewLine(r: Room, modifier: Modifier) {
    val c = talkColours
    Row(modifier, verticalAlignment = Alignment.Top) {
        if (r.typing.isNotEmpty()) {
            Text(stringResource(R.string.typing), fontSize = 15.sp, lineHeight = 20.sp, color = c.accent, maxLines = 2, minLines = 2)
            return@Row
        }
        val p = r.last ?: return@Row
        if (p.own) {
            when (p.status) {
                Status.Sending -> Icon(painterResource(R.drawable.ic_clock), null, Modifier.size(16.dp), tint = c.muted)
                is Status.Failed -> Icon(painterResource(R.drawable.ic_error), null, Modifier.size(16.dp), tint = MaterialTheme.colorScheme.error)
                Status.Read -> Ticks(p.status, c.accent, height = 12.dp)
                Status.Sent -> Ticks(p.status, c.muted, height = 12.dp)
            }
            Spacer(Modifier.width(4.dp))
        }
        val icon = when (p.kind) {
            Kind.Voice -> R.drawable.ic_mic
            Kind.Sticker -> R.drawable.ic_sticker
            Kind.File -> R.drawable.ic_document
            Kind.Photo -> R.drawable.ic_image
            Kind.Video -> R.drawable.ic_video
            Kind.Gif -> R.drawable.ic_gif
            Kind.Call -> R.drawable.ic_call
            else -> null
        }
        if (icon != null) {
            Icon(painterResource(icon), null, Modifier.size(18.dp), tint = c.muted)
            Spacer(Modifier.width(4.dp))
        }
        // Two lines of the last message, the sender first in a group,
        // always two lines' room, so every row is one height.
        val words = previewText(p)
        Text(
            androidx.compose.ui.text.buildAnnotatedString {
                if (p.senderName != null && r.kind == RoomKind.Group) {
                    pushStyle(androidx.compose.ui.text.SpanStyle(color = c.text))
                    append("${p.senderName}: ")
                    pop()
                }
                append(words)
            },
            fontSize = 15.sp, lineHeight = 20.sp, color = c.muted, maxLines = 2, minLines = 2, overflow = TextOverflow.Ellipsis,
            modifier = Modifier.testTag("preview:${r.name}"),
        )
    }
}

/** The preview's words: a voice note's length, else the core's text. */
@Composable
private fun previewText(p: com.danvics.hearth.talk.model.Preview): String = when (p.kind) {
    Kind.Voice -> com.danvics.hearth.talk.call.CallModel.duration(p.durationMs / 1000)
    Kind.Deleted -> stringResource(R.string.deleted)
    Kind.Waiting -> stringResource(R.string.waiting_message)
    Kind.Unreadable -> stringResource(R.string.unreadable)
    Kind.Photo -> p.text.ifEmpty { stringResource(R.string.photo) }
    Kind.Sticker -> stringResource(R.string.sticker)
    else -> p.text
}

private enum class Swipe { Closed, Read, Actions }

/**
 * A row that slides: towards the end it shows Read, towards the start
 * Pin and Mute. Let go past half an action's width and it stays open;
 * a tap on an action runs it and closes the row.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun SwipeRow(room: Room, model: ChatListModel, notDone: (String) -> Unit, content: @Composable () -> Unit) {
    val c = talkColours
    val density = LocalDensity.current
    val action = with(density) { 80.dp.toPx() }
    val state = remember {
        AnchoredDraggableState(
            initialValue = Swipe.Closed,
            anchors = DraggableAnchors {
                Swipe.Read at action
                Swipe.Closed at 0f
                Swipe.Actions at -2 * action
            },
        )
    }
    val scope = rememberCoroutineScope()
    fun run(what: () -> Unit) {
        what()
        scope.launch { state.animateTo(Swipe.Closed) }
    }
    Box(Modifier.fillMaxWidth()) {
        Row(Modifier.matchParentSize()) {
            SwipeAction(R.drawable.ic_mark_read, R.string.mark_read, c.accentFill, c.onAccentFill, "swipe-read:${room.name}") { run { model.markRead(room) } }
            Spacer(Modifier.weight(1f))
            SwipeAction(
                if (room.muted) R.drawable.ic_unmute else R.drawable.ic_mute, if (room.muted) R.string.unmute else R.string.mute,
                c.outline, androidx.compose.ui.graphics.Color.White, "swipe-mute:${room.name}",
            ) { run { model.toggleMute(room, notDone) } }
            SwipeAction(
                if (room.pinned) R.drawable.ic_pin_off else R.drawable.ic_pin, if (room.pinned) R.string.unpin else R.string.pin,
                c.soft, c.onSoft, "swipe-pin:${room.name}",
            ) { run { model.togglePin(room, notDone) } }
        }
        Box(
            Modifier.offset { IntOffset(state.requireOffset().roundToInt(), 0) }
                .anchoredDraggable(state, Orientation.Horizontal),
        ) { content() }
    }
}

@Composable
private fun SwipeAction(icon: Int, label: Int, fill: androidx.compose.ui.graphics.Color, ink: androidx.compose.ui.graphics.Color, tag: String, onClick: () -> Unit) {
    Column(
        Modifier.width(80.dp).fillMaxHeight().background(fill).clickable(onClick = onClick).testTag(tag),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center,
    ) {
        Icon(painterResource(icon), null, tint = ink)
        Spacer(Modifier.height(4.dp))
        Text(stringResource(label), color = ink, style = MaterialTheme.typography.labelMedium)
    }
}
