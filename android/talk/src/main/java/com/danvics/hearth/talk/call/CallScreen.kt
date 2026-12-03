package com.danvics.hearth.talk.call

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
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
    @Composable fun Self(modifier: Modifier)
}

/**
 * The call (docs/design.md, Hearth Talk; the B mockups): the other
 * person's video full screen (their photo, large, when there is none),
 * the name and the call's length at the top, the person's own camera as a
 * rounded tile at the top right, and one row of large round controls at
 * the foot: microphone (white while muted), speaker, camera, end (red).
 */
@Composable
fun CallScreen(model: CallModel, video: CallVideo, pictureKey: String?, picture: suspend () -> String?, onEnded: () -> Unit) {
    val ui by model.ui.collectAsState()
    val remote by model.remoteVideo.collectAsState()
    LaunchedEffect(ui.phase) { if (ui.phase is CallPhase.Ended) onEnded() }
    Box(Modifier.fillMaxSize().background(Color(0xFF101214)).testTag("call")) {
        if (remote && ui.video) {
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
                    is CallPhase.Live -> CallModel.duration(ui.elapsedS)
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
