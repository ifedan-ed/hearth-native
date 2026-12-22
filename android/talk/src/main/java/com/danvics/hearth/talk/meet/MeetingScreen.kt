package com.danvics.hearth.talk.meet

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import com.danvics.hearth.core.MeetingInfo
import com.danvics.hearth.core.MeetingService
import com.danvics.hearth.core.MeetingServiceState
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.ui.rememberAsk
import com.danvics.hearth.talk.ui.talkColours
import kotlinx.coroutines.launch

/**
 * A meeting joined from its link (the web's meeting page, natively): the
 * title and organiser, a name for a visitor not signed in, Join with video
 * or audio only, the lobby's wait, then the call: the others' video, one's
 * own in the corner, who waits (Admit, Deny, for those who let people in),
 * the chat over the call, and the controls. A meeting held on an outside
 * service has one Join, which opens it in a browser; this page stays, with
 * who waits and the door. Label and control only.
 */
@Composable
fun MeetingScreen(model: MeetingModel, media: MeetingMedia, onClose: () -> Unit) {
    val ui by model.ui.collectAsState()
    val c = talkColours
    LaunchedEffect(ui.stage) { if (ui.stage == MeetingStage.Left) onClose() }
    // An outside service's meeting: opened from here only while in front.
    val context = LocalContext.current
    val lifecycle = LocalLifecycleOwner.current
    LifecycleResumeEffect(model) {
        model.visible = true
        onPauseOrDispose { model.visible = false }
    }
    LaunchedEffect(model, lifecycle) { lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) { model.watch() } }
    LaunchedEffect(ui.open) {
        ui.open?.let {
            model.opened()
            MeetingBrowser.service(context, it)
        }
    }
    BackHandler(enabled = ui.chatOpen) { model.setChatOpen(false) }
    Box(Modifier.fillMaxSize().background(if (ui.stage is MeetingStage.InCall) Color.Black else c.page).testTag("meeting")) {
        when (val s = ui.stage) {
            MeetingStage.Loading, MeetingStage.Left -> Unit
            is MeetingStage.Gone -> Centre(stringResource(if (s.ended) R.string.meeting_ended else R.string.meeting_not_found), onClose)
            MeetingStage.TurnedAway -> Centre(stringResource(R.string.lobby_refused), onClose)
            is MeetingStage.InCall -> InCall(model, media, ui)
            else -> BeforeJoining(model, ui)
        }
    }
}

/** A line alone in the middle, and Close. */
@Composable
private fun Centre(text: String, onClose: () -> Unit) {
    Column(Modifier.fillMaxSize().padding(32.dp), verticalArrangement = Arrangement.Center, horizontalAlignment = Alignment.CenterHorizontally) {
        Text(text, style = MaterialTheme.typography.titleMedium, color = talkColours.text, textAlign = TextAlign.Center, modifier = Modifier.testTag("meeting-gone"))
        Spacer(Modifier.height(16.dp))
        TextButton(onClick = onClose) { Text(stringResource(R.string.close)) }
    }
}

/** The meeting before the call: its name, the visitor's name, Join, the lobby. */
@Composable
private fun BeforeJoining(model: MeetingModel, ui: MeetingUi) {
    val c = talkColours
    val info = ui.info ?: return
    Column(
        Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().imePadding().verticalScroll(rememberScrollState()).padding(24.dp),
        verticalArrangement = Arrangement.Center, horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(info.title, fontSize = 24.sp, fontWeight = FontWeight.Medium, color = c.text, textAlign = TextAlign.Center, modifier = Modifier.testTag("meeting-title"))
        Spacer(Modifier.height(6.dp))
        Text(info.organiser, fontSize = 15.sp, color = c.muted)
        if (info.callId != null && info.inCall > 0u) {
            Spacer(Modifier.height(4.dp))
            Text(stringResource(R.string.in_call, info.inCall.toInt()), fontSize = 14.sp, color = c.accent)
        }
        Spacer(Modifier.height(28.dp))
        val service = info.service
        when {
            service != null && service.name == null -> {
                val context = LocalContext.current
                Button(onClick = { MeetingBrowser.page(context, model.page()) }, modifier = Modifier.fillMaxWidth().testTag("meeting-open-page")) {
                    Icon(painterResource(R.drawable.ic_open), null, Modifier.size(20.dp))
                    Spacer(Modifier.width(8.dp))
                    Text(stringResource(R.string.open_in_browser))
                }
            }
            service != null && service.state != MeetingServiceState.READY ->
                Text(serviceNotice(service), fontSize = 17.sp, color = c.text, textAlign = TextAlign.Center, modifier = Modifier.testTag("meeting-service-state"))
            service == null && !info.calls ->
                Text(stringResource(R.string.calls_not_set_up), fontSize = 17.sp, color = c.text, textAlign = TextAlign.Center)
            ui.stage == MeetingStage.Name -> {
                OutlinedTextField(
                    ui.name, model::setName, label = { Text(stringResource(R.string.your_name)) }, singleLine = true,
                    keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Words),
                    modifier = Modifier.fillMaxWidth().testTag("meeting-name"),
                )
                Spacer(Modifier.height(16.dp))
                Button(onClick = model::continueAsGuest, enabled = ui.name.isNotBlank(), modifier = Modifier.fillMaxWidth().testTag("meeting-continue")) {
                    Text(stringResource(R.string.continue_))
                }
            }
            ui.stage == MeetingStage.Waiting -> {
                Text(stringResource(R.string.lobby_waiting), fontSize = 17.sp, color = c.text, modifier = Modifier.testTag("meeting-waiting"))
                Spacer(Modifier.height(16.dp))
                OutlinedButton(onClick = model::cancelWaiting) { Text(stringResource(R.string.cancel)) }
            }
            service != null ->
                Button(onClick = { model.join(video = true) }, modifier = Modifier.fillMaxWidth().testTag("meeting-join-service")) {
                    Icon(painterResource(R.drawable.ic_video), null, Modifier.size(20.dp))
                    Spacer(Modifier.width(8.dp))
                    Text(stringResource(R.string.join_with, service.name.orEmpty()))
                }
            else -> {
                Button(onClick = { model.join(video = true) }, modifier = Modifier.fillMaxWidth().testTag("meeting-join-video")) {
                    Icon(painterResource(R.drawable.ic_video), null, Modifier.size(20.dp))
                    Spacer(Modifier.width(8.dp))
                    Text(stringResource(R.string.join_video))
                }
                Spacer(Modifier.height(10.dp))
                OutlinedButton(onClick = { model.join(video = false) }, modifier = Modifier.fillMaxWidth().testTag("meeting-join-audio")) {
                    Icon(painterResource(R.drawable.ic_mic), null, Modifier.size(20.dp))
                    Spacer(Modifier.width(8.dp))
                    Text(stringResource(R.string.join_audio))
                }
            }
        }
        ui.error?.let {
            Spacer(Modifier.height(12.dp))
            Text(it, color = MaterialTheme.colorScheme.error, fontSize = 14.sp, textAlign = TextAlign.Center)
        }
        // The service has no lobby of its own: Hearth's is kept here.
        if (service != null && info.admits && info.waiting.isNotEmpty()) Lobby(model, info)
        if (service != null && info.organising) Door(model, info, c.text)
    }
}

/** Why an outside service's meeting cannot be joined now. */
@Composable
private fun serviceNotice(service: MeetingService): String = stringResource(
    when (service.state) {
        MeetingServiceState.PREPARING -> R.string.service_preparing
        MeetingServiceState.FAILED -> R.string.service_failed
        MeetingServiceState.UNCERTAIN -> R.string.service_uncertain
        else -> R.string.service_unavailable
    },
    service.name.orEmpty(),
)

/** "Let people in directly" (the organiser's). */
@Composable
private fun Door(model: MeetingModel, info: MeetingInfo, colour: Color) {
    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(top = 8.dp)) {
        Text(stringResource(R.string.let_in_directly), color = colour, fontSize = 14.sp, modifier = Modifier.weight(1f))
        Switch(info.door, model::setDoor, modifier = Modifier.testTag("meeting-door"))
    }
}

/** In the call: video, who waits, the chat, the controls. */
@Composable
private fun InCall(model: MeetingModel, media: MeetingMedia, ui: MeetingUi) {
    val unread by media.unread.collectAsState()
    var ending by remember { mutableStateOf(false) }
    Box(Modifier.fillMaxSize()) {
        media.Remote(Modifier.fillMaxSize())
        Column(Modifier.fillMaxWidth().statusBarsPadding().padding(16.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    ui.info?.title.orEmpty(), color = Color.White, fontSize = 18.sp, fontWeight = FontWeight.Medium,
                    modifier = Modifier.weight(1f).testTag("meeting-in-call"),
                )
                Box(Modifier.size(96.dp, 128.dp).clip(RoundedCornerShape(16.dp)).background(Color.DarkGray)) { media.Self(Modifier.fillMaxSize()) }
            }
            val info = ui.info
            if (info != null && info.admits && info.waiting.isNotEmpty()) Lobby(model, info)
            if (info != null && info.organising) Door(model, info, Color.White)
        }
        val microphone = rememberAsk(android.Manifest.permission.RECORD_AUDIO, model::toggleMic)
        val camera = rememberAsk(android.Manifest.permission.CAMERA, model::toggleCamera)
        Row(
            Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(bottom = 24.dp),
            horizontalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Round(if (ui.mic) R.drawable.ic_mic_on else R.drawable.ic_mic_off, if (ui.mic) R.string.mute else R.string.unmute, "meeting-mic", !ui.mic, onClick = if (ui.mic) model::toggleMic else microphone)
            Round(if (ui.camera) R.drawable.ic_video_on else R.drawable.ic_video_off, R.string.camera, "meeting-camera", !ui.camera, onClick = if (ui.camera) model::toggleCamera else camera)
            Box {
                Round(R.drawable.ic_chat, R.string.chat, "meeting-chat", false) { model.setChatOpen(true) }
                if (unread > 0) {
                    Box(Modifier.align(Alignment.TopEnd).size(18.dp).clip(CircleShape).background(talkColours.accent), contentAlignment = Alignment.Center) {
                        Text("$unread", color = Color.White, fontSize = 11.sp)
                    }
                }
            }
            Round(R.drawable.ic_call_end, R.string.end_meeting, "meeting-leave", false, end = true) {
                // Those who may let people in (the organiser and the event's
                // Hearth people) may also end the call for everyone.
                if (ui.info?.admits == true && !ui.endRefused) ending = true else model.leave()
            }
        }
        if (ui.chatOpen) ChatPanel(media) { model.setChatOpen(false) }
    }
    if (ending) {
        androidx.compose.material3.AlertDialog(
            onDismissRequest = { ending = false },
            title = { Text(stringResource(R.string.end_meeting)) },
            confirmButton = {
                TextButton(onClick = { ending = false; model.leave(endForEveryone = true) }, modifier = Modifier.testTag("meeting-end-all")) {
                    Text(stringResource(R.string.end_for_everyone), color = MaterialTheme.colorScheme.error)
                }
            },
            dismissButton = {
                TextButton(onClick = { ending = false; model.leave() }, modifier = Modifier.testTag("meeting-leave-only")) {
                    Text(stringResource(R.string.leave))
                }
            },
        )
    }
}

/** Who waits to be let in, with Admit and Deny each, and Admit all. */
@Composable
private fun Lobby(model: MeetingModel, info: MeetingInfo) {
    Column(
        Modifier.padding(top = 12.dp).fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(Color.Black.copy(alpha = 0.6f)).padding(12.dp)
            .testTag("meeting-lobby"),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(stringResource(R.string.waiting_to_join), color = Color.White, fontWeight = FontWeight.Medium, modifier = Modifier.weight(1f))
            if (info.waiting.size > 1) TextButton(onClick = { model.admit(emptyList(), true) }) { Text(stringResource(R.string.admit_all)) }
        }
        for (w in info.waiting) {
            Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.heightIn(min = 44.dp)) {
                Text(w.name, color = Color.White, modifier = Modifier.weight(1f))
                TextButton(onClick = { model.admit(listOf(w.who), false) }, modifier = Modifier.testTag("deny:${w.name}")) { Text(stringResource(R.string.deny)) }
                TextButton(onClick = { model.admit(listOf(w.who), true) }, modifier = Modifier.testTag("admit:${w.name}")) { Text(stringResource(R.string.admit)) }
            }
        }
    }
}

/** The meeting's chat over the call: its lines and a field. */
@Composable
private fun ChatPanel(media: MeetingMedia, onClose: () -> Unit) {
    val c = talkColours
    val lines by media.chat.collectAsState()
    var draft by remember { mutableStateOf("") }
    val scope = rememberCoroutineScope()
    Column(Modifier.fillMaxSize().background(c.page).statusBarsPadding().navigationBarsPadding().imePadding().testTag("meeting-chat-panel")) {
        Row(Modifier.fillMaxWidth().height(56.dp).padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(stringResource(R.string.chat), fontSize = 18.sp, fontWeight = FontWeight.Medium, color = c.text, modifier = Modifier.weight(1f).padding(start = 8.dp))
            TextButton(onClick = onClose, modifier = Modifier.testTag("meeting-chat-close")) { Text(stringResource(R.string.close)) }
        }
        LazyColumn(Modifier.weight(1f).fillMaxWidth().padding(horizontal = 16.dp)) {
            items(lines, key = { it.id }) { l ->
                Column(Modifier.fillMaxWidth().padding(vertical = 6.dp), horizontalAlignment = if (l.mine) Alignment.End else Alignment.Start) {
                    if (!l.mine) Text(l.name, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, color = c.accent)
                    Text(
                        l.text, color = if (l.mine) c.onAccentFill else c.text, fontSize = 16.sp,
                        modifier = Modifier.clip(RoundedCornerShape(18.dp)).background(if (l.mine) c.accentFill else c.high).padding(horizontal = 14.dp, vertical = 9.dp),
                    )
                }
            }
        }
        Row(Modifier.fillMaxWidth().padding(12.dp), verticalAlignment = Alignment.CenterVertically) {
            OutlinedTextField(
                draft, { draft = it }, placeholder = { Text(stringResource(R.string.message)) }, maxLines = 4,
                modifier = Modifier.weight(1f).testTag("meeting-chat-field"),
            )
            Spacer(Modifier.width(8.dp))
            Box(
                Modifier.size(48.dp).clip(CircleShape).background(c.accentFill)
                    .clickable(enabled = draft.isNotBlank()) { val t = draft; scope.launch { if (media.say(t)) draft = "" } }
                    .testTag("meeting-chat-send"),
                contentAlignment = Alignment.Center,
            ) { Icon(painterResource(R.drawable.ic_send), stringResource(R.string.send), tint = c.onAccentFill) }
        }
    }
}

/** One of the call's round controls: white while off, red to leave. */
@Composable
private fun Round(icon: Int, label: Int, tag: String, off: Boolean, end: Boolean = false, onClick: () -> Unit) {
    val fill = when {
        end -> MaterialTheme.colorScheme.error
        off -> Color.White
        else -> Color.White.copy(alpha = 0.18f)
    }
    Box(Modifier.size(60.dp).clip(CircleShape).background(fill).clickable(onClick = onClick).testTag(tag), contentAlignment = Alignment.Center) {
        Icon(painterResource(icon), stringResource(label), tint = if (off) Color.Black else Color.White)
    }
}
