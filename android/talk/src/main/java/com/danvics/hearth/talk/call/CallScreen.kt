package com.danvics.hearth.talk.call

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.border
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.ui.Avatar

/**
 * What draws a call's video: the other side full screen, the person's
 * own camera in the corner. LiveKitEngine draws LiveKit's tracks; the
 * test builds' sample calls draw stills.
 */
interface CallVideo {
    @Composable fun Remote(modifier: Modifier)
    /** One of the others' cameras, by LiveKit identity (a group call's grid). */
    @Composable fun Person(id: String, modifier: Modifier)
    @Composable fun Self(modifier: Modifier)
}

/**
 * The call (docs/design.md, Hearth Talk; the B mockups): the other
 * person's video full screen (their photo, large, when there is none),
 * the name and the call's length at the top, the person's own camera as a
 * rounded tile at the top right, and one row of large round controls at
 * the foot: microphone (white while muted), speaker, camera, share screen
 * (white while shared), end (red). While this phone's screen is shared it says
 * so under the call's length, with Stop sharing.
 * With two or more others (a group's call), a grid of them in pages of
 * four ([CallGrid]: whoever speaks is on the first page), swiped through.
 * In a call split into breakout rooms (by the host, on the web) the room
 * and its time left stand under the call's length, a host's broadcast
 * under them, and the room's whiteboard, once someone opens it, between
 * the top and the controls, hidden and shown again by its own button.
 * On hold for an ordinary phone call, it says so, with Resume.
 */
@Composable
fun CallScreen(model: CallModel, video: CallVideo, devices: CallDevices, pictureKey: String?, picture: suspend () -> String?, onResume: () -> Unit) {
    val ui by model.ui.collectAsState()
    val remote by model.remoteVideo.collectAsState()
    var boardHidden by remember { mutableStateOf(false) }
    // The room's board, while shown, takes the grid's place (as on Apple):
    // drawn over it, the tiles showed around its edges.
    val boardShown = ui.board?.shown == true && !boardHidden
    // The caller's ringback while it rings (Ringback: the voice call's
    // stream, the system's own supervisory tone).
    val ringback = remember { Ringback() }
    LaunchedEffect(ui.ringing) { ringback.set(ui.ringing) }
    androidx.compose.runtime.DisposableEffect(Unit) { onDispose { ringback.set(false) } }
    Box(Modifier.fillMaxSize().background(Color(0xFF101214)).testTag("call").semantics { stateDescription = if (ui.ringing) "ringing" else "" }) {
        if (ui.people.size >= 2) {
            if (!boardShown) {
                // Under the self view when the camera is on, so it covers no one,
                // and under the breakout room's line and a host's broadcast.
                val words = 84.dp + (if (ui.breakoutRoom > 0) 24.dp else 0.dp) + (if (ui.said != null) 64.dp else 0.dp) +
                    (if (ui.sharing) 84.dp else 0.dp)
                Grid(ui.people, video, top = if (ui.camera) maxOf(196.dp, words) else words)
            }
        } else if (remote) {
            // The other's picture whenever it comes: a voice call where they
            // turn their camera on or share their screen shows it (it was
            // shown in video calls alone, so the phone kept their photo).
            video.Remote(Modifier.fillMaxSize())
        } else {
            Avatar(ui.name, 160.dp, pictureKey, picture, Modifier.align(Alignment.Center))
        }
        // The shades that keep the white words and controls readable.
        Box(Modifier.fillMaxWidth().height(200.dp).background(Brush.verticalGradient(listOf(Color.Black.copy(alpha = 0.45f), Color.Transparent))))
        Box(
            Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(240.dp)
                .background(Brush.verticalGradient(listOf(Color.Transparent, Color.Black.copy(alpha = 0.45f)))),
        )
        Column(Modifier.statusBarsPadding().padding(start = 20.dp, top = 16.dp)) {
            Text(ui.name, color = Color.White, fontSize = 24.sp, modifier = Modifier.testTag("call-name"))
            Text(
                when (ui.phase) {
                    CallPhase.Connecting -> stringResource(R.string.connecting)
                    CallPhase.Calling -> stringResource(R.string.calling)
                    is CallPhase.Live -> if (ui.held) stringResource(R.string.on_hold) else if (ui.reconnecting) stringResource(R.string.reconnecting) else CallModel.duration(ui.elapsedS)
                    is CallPhase.Ended -> (ui.phase as CallPhase.Ended).problem?.takeIf(String::isNotEmpty) ?: stringResource(R.string.call_ended)
                },
                color = Color.White.copy(alpha = 0.85f), fontSize = 15.sp, letterSpacing = 0.3.sp,
                modifier = Modifier.padding(top = 4.dp).testTag("call-time"),
            )
            if (ui.breakoutRoom > 0) RoomLine(ui.breakoutRoom, ui.breakoutEndsMs)
            ui.said?.let { Said(it, model::dismissSaid) }
            if (ui.sharing || ui.shareFailed) {
                Text(
                    stringResource(if (ui.sharing) R.string.sharing_screen else R.string.share_failed),
                    color = Color.White, fontSize = 15.sp, modifier = Modifier.padding(top = 4.dp).testTag(if (ui.sharing) "call-sharing" else "call-share-failed"),
                )
            }
            if (ui.sharing) Pill(stringResource(R.string.stop_sharing), Color(0xFFFF6B60), "call-share-stop", model::stopSharing)
            if (ui.held && ui.phase !is CallPhase.Ended) Pill(stringResource(R.string.resume), Color.White, "call-resume", onResume)
            if (ui.mayEndForEveryone && ui.phase !is CallPhase.Ended) Pill(stringResource(R.string.end_for_everyone), Color(0xFFFF6B60), "call-end-all", model::endForEveryone)
        }
        val board = ui.board
        if (board != null && board.shown) {
            Box(
                Modifier.align(Alignment.TopEnd).statusBarsPadding().padding(top = if (ui.camera) 188.dp else 16.dp, end = 16.dp).size(48.dp)
                    .clip(RoundedCornerShape(24.dp)).background(Color.White.copy(alpha = 0.2f)).clickable { boardHidden = !boardHidden }
                    .testTag("call-board-toggle").semantics { role = Role.Button },
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    painterResource(R.drawable.ic_whiteboard),
                    stringResource(if (boardHidden) R.string.show_whiteboard else R.string.hide_whiteboard), Modifier.size(24.dp), tint = Color.White,
                )
            }
            if (!boardHidden) {
                BoardCanvas(
                    board,
                    Modifier.fillMaxWidth().statusBarsPadding().navigationBarsPadding()
                        .padding(start = 16.dp, end = 16.dp, top = 260.dp, bottom = 132.dp).fillMaxSize(),
                )
            }
        }
        if (ui.camera) {
            Box(
                Modifier.align(Alignment.TopEnd).statusBarsPadding().padding(top = 16.dp, end = 16.dp).size(112.dp, 164.dp)
                    .shadow(12.dp, RoundedCornerShape(20.dp)).clip(RoundedCornerShape(20.dp)).clickable { model.flipCamera() }
                    .testTag("self-view"),
            ) { video.Self(Modifier.fillMaxSize()) }
        }
        Controls(ui, model, devices, Modifier.align(Alignment.BottomCenter))
    }
}

/** The row at the foot: as large as five fit across the phone. */
@Composable
private fun Controls(ui: CallUi, model: CallModel, devices: CallDevices, modifier: Modifier) {
    BoxWithConstraints(modifier.fillMaxWidth().navigationBarsPadding().padding(start = 16.dp, end = 16.dp, bottom = 40.dp)) {
        // Four round ones, End 1.3 times as wide, and 8 dp between them.
        val size = ((maxWidth - 32.dp) / 5.3f).coerceAtMost(68.dp)
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
            Control(
                if (ui.microphone) R.drawable.ic_mic_on else R.drawable.ic_mic_off, R.string.microphone, on = !ui.microphone,
                tag = "call-mic", size = size, onClick = devices.microphone,
            )
            Sound(ui, model, size)
            Control(
                if (ui.camera) R.drawable.ic_video_on else R.drawable.ic_video_off, R.string.camera_on, on = false,
                tag = "call-camera", size = size, onClick = devices.camera,
            )
            Control(
                R.drawable.ic_share_screen, if (ui.sharing) R.string.stop_sharing else R.string.share_screen, on = ui.sharing,
                tag = "call-share", size = size, enabled = !ui.held && (ui.phase is CallPhase.Calling || ui.phase is CallPhase.Live), onClick = devices.screen,
            )
            Box(
                Modifier.size(size * 1.3f, size).clip(RoundedCornerShape(size / 2)).background(Color(0xFFE5372C))
                    .clickable(onClick = model::hangUp).testTag("call-end").semantics { role = Role.Button },
                contentAlignment = Alignment.Center,
            ) {
                Icon(painterResource(R.drawable.ic_call_end), stringResource(R.string.end_call), Modifier.size(30.dp), tint = Color.White)
            }
        }
    }
}

/**
 * The others in pages of [CallGrid.PAGE], two by two, between the top
 * line and the controls; a page's dots under it when there are more.
 * Each tile is the person's camera, or their initials; the one speaking
 * has a white ring.
 */
@Composable
private fun Grid(people: List<CallPerson>, video: CallVideo, top: androidx.compose.ui.unit.Dp) {
    val pages = CallGrid.pages(people)
    val pager = rememberPagerState { pages.size }
    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().padding(top = top, bottom = 132.dp).testTag("call-grid")) {
        HorizontalPager(pager, Modifier.weight(1f).fillMaxWidth()) { page ->
            val on = pages[page]
            Column(Modifier.fillMaxSize().padding(horizontal = 8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                // Always two by two: a page with fewer keeps the tiles' size.
                for (row in on.chunked(2) + List(2 - (on.size + 1) / 2) { emptyList<CallPerson>() }) {
                    Row(Modifier.weight(1f).fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        for (p in row) Tile(p, video, Modifier.weight(1f).fillMaxHeight())
                        repeat(2 - row.size) { Box(Modifier.weight(1f)) }
                    }
                }
            }
        }
        if (pages.size > 1) {
            Row(Modifier.align(Alignment.CenterHorizontally).padding(top = 10.dp).testTag("call-pages"), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                repeat(pages.size) { i ->
                    Box(Modifier.size(7.dp).clip(RoundedCornerShape(4.dp)).background(Color.White.copy(alpha = if (i == pager.currentPage) 1f else 0.4f)))
                }
            }
        }
    }
}

@Composable
private fun Tile(p: CallPerson, video: CallVideo, modifier: Modifier) {
    val shape = RoundedCornerShape(18.dp)
    Box(
        modifier.clip(shape).background(Color(0xFF26292C))
            .then(if (p.speaking) Modifier.border(2.dp, Color.White, shape) else Modifier)
            .testTag("call-tile-${p.id}").semantics { contentDescription = p.name },
        contentAlignment = Alignment.Center,
    ) {
        if (p.video) video.Person(p.id, Modifier.fillMaxSize()) else Avatar(p.name, 72.dp, null, { null })
        Text(
            p.name, color = Color.White, fontSize = 13.sp, maxLines = 1,
            modifier = Modifier.align(Alignment.BottomStart).padding(8.dp)
                .background(Color.Black.copy(alpha = 0.45f), RoundedCornerShape(8.dp)).padding(horizontal = 6.dp, vertical = 2.dp),
        )
    }
}

/** The breakout room this device is in, and the time left on the host's timer. */
@Composable
private fun RoomLine(room: Int, endsMs: Long?) {
    var now by remember { mutableStateOf(System.currentTimeMillis()) }
    LaunchedEffect(endsMs) {
        while (endsMs != null) {
            now = System.currentTimeMillis()
            kotlinx.coroutines.delay(1000)
        }
    }
    val left = endsMs?.let { CallModel.duration(((it - now) / 1000).coerceAtLeast(0)) }
    Text(
        listOfNotNull(stringResource(R.string.breakout_room, room), left).joinToString(" · "),
        color = Color.White, fontSize = 15.sp, modifier = Modifier.padding(top = 4.dp).testTag("call-room"),
    )
}

/** A button of words on a dark pill under the call's lines: a host's End
 *  for everyone (the web's sits in the call's top bar), and Resume. */
@Composable
private fun Pill(words: String, colour: Color, tag: String, onClick: () -> Unit) {
    Box(
        Modifier.padding(top = 12.dp).height(48.dp).clip(RoundedCornerShape(24.dp)).background(Color.Black.copy(alpha = 0.55f))
            .clickable(onClick = onClick).padding(horizontal = 18.dp).testTag(tag).semantics { role = Role.Button },
        contentAlignment = Alignment.Center,
    ) {
        Text(words, color = colour, fontSize = 16.sp)
    }
}

/** A host's broadcast to every room, until dismissed. */
@Composable
private fun Said(text: String, onDismiss: () -> Unit) {
    Row(
        Modifier.padding(top = 12.dp, end = 20.dp).clip(RoundedCornerShape(18.dp)).background(Color.Black.copy(alpha = 0.55f))
            .padding(start = 16.dp).testTag("call-said"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(text, color = Color.White, fontSize = 16.sp, modifier = Modifier.weight(1f, fill = false))
        Box(Modifier.size(48.dp).clickable(onClick = onDismiss).semantics { role = Role.Button }, contentAlignment = Alignment.Center) {
            Icon(painterResource(R.drawable.ic_close), stringResource(R.string.dismiss), Modifier.size(20.dp), tint = Color.White)
        }
    }
}

/** The speaker, on or off; with a Bluetooth device there, the choice of
 *  where the sound goes. */
@Composable
private fun Sound(ui: CallUi, model: CallModel, size: Dp) {
    val audio = ui.audio
    if (audio == null || CallRoute.Bluetooth !in audio.available) {
        Control(R.drawable.ic_speaker, R.string.speaker, on = ui.speaker, tag = "call-speaker", size = size, onClick = model::toggleSpeaker)
        return
    }
    var choosing by remember { mutableStateOf(false) }
    Box {
        Control(R.drawable.ic_speaker, R.string.sound, on = ui.speaker, tag = "call-speaker", size = size, onClick = { choosing = true })
        DropdownMenu(choosing, onDismissRequest = { choosing = false }, modifier = Modifier.testTag("call-routes")) {
            for (route in audio.available) {
                DropdownMenuItem(
                    text = {
                        Text(
                            when (route) {
                                CallRoute.Earpiece -> stringResource(R.string.route_phone)
                                CallRoute.Speaker -> stringResource(R.string.speaker)
                                CallRoute.Headset -> stringResource(R.string.route_headset)
                                CallRoute.Bluetooth -> audio.bluetooth ?: stringResource(R.string.route_bluetooth)
                            },
                        )
                    },
                    trailingIcon = if (route == audio.route) ({ Icon(painterResource(R.drawable.ic_selected), stringResource(R.string.selected_one)) }) else null,
                    onClick = { choosing = false; model.route(route) },
                    modifier = Modifier.testTag("route:${route.name}"),
                )
            }
        }
    }
}

/** One round control: frosted white, or solid white while [on]. */
@Composable
private fun Control(icon: Int, label: Int, on: Boolean, tag: String, size: Dp, enabled: Boolean = true, onClick: () -> Unit) {
    val words = stringResource(label)
    Box(
        Modifier.size(size).clip(RoundedCornerShape(size / 2)).background(if (on) Color.White else Color.White.copy(alpha = 0.2f))
            .clickable(enabled = enabled, onClick = onClick).testTag(tag)
            .semantics { role = Role.Switch; stateDescription = if (on) "on" else "off" },
        contentAlignment = Alignment.Center,
    ) {
        Icon(painterResource(icon), words, Modifier.size(28.dp), tint = if (on) Color(0xFF111111) else Color.White.copy(alpha = if (enabled) 1f else 0.4f))
    }
}

