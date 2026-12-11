package com.danvics.hearth.talk.call

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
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
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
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
 * the foot: microphone (white while muted), speaker, camera, end (red).
 * With two or more others (a group's call), a grid of them in pages of
 * four ([CallGrid]: whoever speaks is on the first page), swiped through.
 */
@Composable
fun CallScreen(model: CallModel, video: CallVideo, pictureKey: String?, picture: suspend () -> String?, onEnded: () -> Unit) {
    val ui by model.ui.collectAsState()
    val remote by model.remoteVideo.collectAsState()
    LaunchedEffect(ui.phase) { if (ui.phase is CallPhase.Ended) onEnded() }
    Box(Modifier.fillMaxSize().background(Color(0xFF101214)).testTag("call")) {
        if (ui.people.size >= 2) {
            // Under the self view when the camera is on, so it covers no one.
            Grid(ui.people, video, top = if (ui.camera) 196.dp else 84.dp)
        } else if (remote && ui.video) {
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
                    is CallPhase.Live -> if (ui.reconnecting) stringResource(R.string.reconnecting) else CallModel.duration(ui.elapsedS)
                    is CallPhase.Ended -> stringResource(R.string.call_ended)
                },
                color = Color.White.copy(alpha = 0.85f), fontSize = 15.sp, letterSpacing = 0.3.sp,
                modifier = Modifier.padding(top = 4.dp).testTag("call-time"),
            )
        }
        if (ui.camera) {
            Box(
                Modifier.align(Alignment.TopEnd).statusBarsPadding().padding(top = 16.dp, end = 16.dp).size(112.dp, 164.dp)
                    .shadow(12.dp, RoundedCornerShape(20.dp)).clip(RoundedCornerShape(20.dp)).clickable { model.flipCamera() }
                    .testTag("self-view"),
            ) { video.Self(Modifier.fillMaxSize()) }
        }
        Row(
            Modifier.align(Alignment.BottomCenter).fillMaxWidth().navigationBarsPadding().padding(start = 16.dp, end = 16.dp, bottom = 40.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Control(
                if (ui.microphone) R.drawable.ic_mic_on else R.drawable.ic_mic_off, R.string.microphone, on = !ui.microphone,
                tag = "call-mic", onClick = model::toggleMicrophone,
            )
            Control(R.drawable.ic_speaker, R.string.speaker, on = ui.speaker, tag = "call-speaker", onClick = model::toggleSpeaker)
            Control(
                if (ui.camera) R.drawable.ic_video_on else R.drawable.ic_video_off, R.string.camera_on, on = false,
                tag = "call-camera", onClick = model::toggleCamera,
            )
            Box(
                Modifier.size(96.dp, 68.dp).clip(RoundedCornerShape(34.dp)).background(Color(0xFFE5372C))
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

/** One round control: frosted white, or solid white while [on]. */
@Composable
private fun Control(icon: Int, label: Int, on: Boolean, tag: String, onClick: () -> Unit) {
    val words = stringResource(label)
    Box(
        Modifier.size(68.dp).clip(RoundedCornerShape(34.dp)).background(if (on) Color.White else Color.White.copy(alpha = 0.2f))
            .clickable(onClick = onClick).testTag(tag)
            .semantics { role = Role.Switch; stateDescription = if (on) "on" else "off" },
        contentAlignment = Alignment.Center,
    ) {
        Icon(painterResource(icon), words, Modifier.size(28.dp), tint = if (on) Color(0xFF111111) else Color.White)
    }
}
