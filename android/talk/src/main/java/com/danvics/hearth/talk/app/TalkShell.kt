package com.danvics.hearth.talk.app

import android.Manifest
import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.Icon
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.lifecycle.viewmodel.compose.viewModel
import com.danvics.hearth.platform.rememberCameraShot
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.attach.AttachSheet
import com.danvics.hearth.talk.call.CallModel
import com.danvics.hearth.talk.call.CallScreen
import com.danvics.hearth.talk.call.LiveKitEngine
import com.danvics.hearth.talk.chat.ChatModel
import com.danvics.hearth.talk.chat.ChatScreen
import com.danvics.hearth.talk.list.CallsScreen
import com.danvics.hearth.talk.list.ChatListModel
import com.danvics.hearth.talk.list.ChatListScreen
import com.danvics.hearth.talk.list.NewChatScreen
import com.danvics.hearth.talk.list.Pictures
import com.danvics.hearth.talk.list.pictureKey
import com.danvics.hearth.talk.model.TalkEvent
import com.danvics.hearth.talk.model.Times
import com.danvics.hearth.talk.call.RingingScreen
import com.danvics.hearth.talk.platform.Calls
import com.danvics.hearth.talk.platform.LockScreen
import com.danvics.hearth.talk.platform.LockedBlank
import com.danvics.hearth.talk.platform.Media
import com.danvics.hearth.talk.settings.SettingsScreen
import com.danvics.hearth.talk.ui.talkColours
import java.time.ZoneId
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch

/** Width from which the list and the open chat stand side by side: the
 *  list's 380 dp and 400 dp for a chat's header and composer. Narrower
 *  (a 7-inch tablet upright, 600 dp), the chat opens over the list as on
 *  a phone: beside it, it was too narrow for both (Play's screenshots,
 *  2026-12-03). */
private val WIDE = 780.dp

/** The three places of the navigation bar. */
enum class Place { Chats, Calls, Settings }

/** A call on the screen: started here ([callId] null) or answered.
 *  [serial]: each call put on the screen its own, so its model is its own
 *  (keyed by room and call alone, a second call started in the same chat
 *  took the first one's ended model and closed at once). */
data class CallArgs(val roomId: Long, val name: String, val video: Boolean, val callId: Long?, val serial: Long = serials.incrementAndGet())

private val serials = java.util.concurrent.atomic.AtomicLong()

/**
 * The call on the screen, held by the process and not by the activity: a
 * rotation keeps the call's screen (its model is the activity's view
 * model, which outlives it too), and a new process starts with none, so
 * no call is ever joined again from saved state or an intent read twice.
 * The shell clears it when it goes for good.
 */
internal object OnCall {
    val args = MutableStateFlow<CallArgs?>(null)
}

/**
 * The signed-in app: the navigation bar (Chats, Calls, Settings), the
 * open chat over the list on a phone or beside it on a tablet, New chat,
 * the attach sheet and the call. Calls go through the system's call
 * handling (Calls); the core's incoming calls ring there. While the lock
 * screen is up ([locked]) only a call shows, live or ringing (LockScreen).
 */
@Composable
fun TalkShell(parts: TalkParts, server: String, locked: Boolean, onSignOut: () -> Unit, session: Int = 0) {
    val tone = parts.tone
    // Links to Hearth's own paths open on the server signed in to.
    val origin = if (server.contains("://")) server else "https://$server"
    androidx.compose.runtime.CompositionLocalProvider(
        com.danvics.hearth.talk.platform.LocalHearthOrigin provides origin,
        com.danvics.hearth.talk.platform.LocalTalkSession provides session,
    ) {
        if (tone != null) {
            androidx.compose.runtime.CompositionLocalProvider(com.danvics.hearth.talk.ui.LocalTone provides tone) { Shell(parts, server, locked, onSignOut) }
        } else {
            Shell(parts, server, locked, onSignOut)
        }
    }
}

@Composable
private fun Shell(parts: TalkParts, server: String, locked: Boolean, onSignOut: () -> Unit) {
    val talk = parts.talk
    val settingsContext = androidx.compose.ui.platform.LocalContext.current
    val settings = remember { com.danvics.hearth.talk.platform.TalkSettings(settingsContext.applicationContext) }
    val context = LocalContext.current
    val times = remember { Times(ZoneId.systemDefault(), System::currentTimeMillis) }
    val session = com.danvics.hearth.talk.platform.LocalTalkSession.current
    val list: ChatListModel = viewModel(key = "list-$session") { ChatListModel(talk, times) }
    val pictures = remember(talk) { Pictures { r -> talk.picture(r.id) } }
    var place by rememberSaveable { mutableStateOf(Place.Chats) }
    var open by rememberSaveable { mutableStateOf<Long?>(null) }
    var newChat by rememberSaveable { mutableStateOf(false) }
    val call by OnCall.args.collectAsState()
    // The shell gone for good (signed out, the activity closed; not a
    // rotation): its call's screen goes with it.
    DisposableEffect(talk) {
        onDispose { if ((context as? android.app.Activity)?.isChangingConfigurations != true) OnCall.args.value = null }
    }

    // The core's incoming calls ring in the system; its answers come back.
    LaunchedEffect(talk) {
        Calls.register(context)
        talk.events.collect { e ->
            when (e) {
                is TalkEvent.CallIncoming -> Calls.incoming(context, e.invite)
                // The live stream's word beside the push's: answered or
                // declined on another device, or over.
                is TalkEvent.RingStopped -> Calls.ringStopped(context, e.callId, answered = talk.room(e.roomId)?.call?.active == true)
                else -> Unit
            }
        }
    }
    // A message notification's tap: its chat opens.
    LaunchedEffect(Unit) {
        com.danvics.hearth.talk.platform.ChatNotifications.opened.collect { id ->
            if (id != null) {
                open = id
                place = Place.Chats
                newChat = false
                com.danvics.hearth.talk.platform.ChatNotifications.opened.value = null
            }
        }
    }
    // A chat read (here, or on another device while the app is open) loses
    // its notification: the push of its reading reaches a closed app.
    val listed by list.ui.collectAsState()
    LaunchedEffect(listed) {
        val shown = com.danvics.hearth.talk.platform.ChatNotifications.shown(context)
        for (r in listed.pinned + listed.rows) {
            if (r.room.unread == 0 && r.room.id in shown) com.danvics.hearth.talk.platform.ChatNotifications.clear(context, r.room.id)
        }
    }
    val request by Calls.requests.collectAsState()
    LaunchedEffect(request) {
        when (val r = request) {
            is Calls.Request.Answer -> OnCall.args.value = CallArgs(r.roomId, r.name, r.video, r.callId)
            is Calls.Request.Decline -> runCatching { talk.declineCall(r.roomId, r.callId) }
            else -> Unit
        }
        if (request !is Calls.Request.HangUp) Calls.requests.value = null
    }
    val startCall = { roomId: Long, name: String, video: Boolean ->
        Calls.outgoing(context, roomId, name, video)
        OnCall.args.value = CallArgs(roomId, name, video, null)
    }

    call?.let { args ->
        CallHost(parts, args, pictures) { OnCall.args.value = null }
        return
    }
    // The lock screen up and no call on the screen: the ringing call, or
    // nothing of the account.
    val system by Calls.connection.collectAsState()
    val ringing = system?.takeIf { it.state == android.telecom.Connection.STATE_RINGING }
    when (LockScreen.view(locked, onCall = false, ringing = ringing != null)) {
        LockScreen.View.Ringing -> {
            ringing?.let { c -> RingingScreen(c.name, c.video, onAnswer = { Calls.answer(context, c.answerToken) }, onDecline = c::onReject) }
            return
        }
        LockScreen.View.Nothing -> {
            LockedBlank()
            return
        }
        LockScreen.View.App, LockScreen.View.Call -> Unit
    }
    if (newChat) {
        BackHandler { newChat = false }
        NewChatScreen(talk, onBack = { newChat = false }) { id -> newChat = false; open = id; place = Place.Chats }
        return
    }

    BoxWithConstraints(Modifier.fillMaxSize().background(talkColours.page)) {
        val wide = maxWidth >= WIDE
        val chat: @Composable (Long, Boolean) -> Unit = { id, showBack ->
            val model: ChatModel = viewModel(key = "chat-$session-$id") {
                ChatModel(talk, times, id).also {
                    it.recognizer = parts.recognizer
                    it.transcribesByItself = settings.transcribe
                    it.makesPreviews = settings.linkPreviews
                }
            }
            // On the screen while the app is in front: no notification for
            // it, and the one it had goes.
            androidx.lifecycle.compose.LifecycleResumeEffect(id) {
                com.danvics.hearth.talk.platform.ChatNotifications.onScreen = id
                com.danvics.hearth.talk.platform.ChatNotifications.clear(context, id)
                onPauseOrDispose {
                    if (com.danvics.hearth.talk.platform.ChatNotifications.onScreen == id) com.danvics.hearth.talk.platform.ChatNotifications.onScreen = null
                }
            }
            BackHandler(enabled = showBack) { open = null }
            ChatHost(model, times, pictures, list, showBack, onBack = { open = null }) { video ->
                model.ui.value.room?.let { startCall(it.id, it.name, video) }
            }
        }
        if (!wide && open != null) {
            chat(open!!, true)
            return@BoxWithConstraints
        }
        val bar = PaddingValues(bottom = 80.dp)
        Row(Modifier.fillMaxSize()) {
            // Beside a chat, the list is drawn into a layer of its own and
            // kept: scrolling the chat redraws the chat alone, not the
            // list's pictures every frame (measured: the drawing, not the
            // layout, was the tablet's cost).
            Box(
                Modifier.then(
                    if (wide) Modifier.width(380.dp).graphicsLayer(compositingStrategy = CompositingStrategy.Offscreen)
                    else Modifier.weight(1f),
                ).fillMaxHeight(),
            ) {
                when (place) {
                    Place.Chats -> ChatListScreen(list, parts.accountName, parts.accountPicture, pictures, open, { open = it.id }, { place = Place.Settings }, bar)
                    Place.Calls -> CallsScreen(list, pictures, bar, { r, video -> startCall(r.id, r.name, video) }) { r ->
                        r.call?.let { c -> OnCall.args.value = CallArgs(r.id, r.name, c.video, c.id) }
                    }
                    Place.Settings -> SettingsScreen(parts.accountName, parts.accountPicture, server, bar, onSignOut, settings,
                        canTranscribe = parts.recognizer?.available == true)
                }
                if (place == Place.Chats) {
                    FloatingActionButton(
                        onClick = { newChat = true },
                        shape = RoundedCornerShape(20.dp),
                        containerColor = talkColours.soft, contentColor = talkColours.onSoft,
                        modifier = Modifier.align(Alignment.BottomEnd).navigationBarsPadding().padding(end = 16.dp, bottom = 96.dp).size(64.dp).testTag("new-chat-button"),
                    ) { Icon(painterResource(R.drawable.ic_compose), stringResource(R.string.new_chat)) }
                }
                NavBar(place, list, Modifier.align(Alignment.BottomCenter)) { place = it }
            }
            if (wide) {
                VerticalDivider(color = talkColours.divider)
                Box(Modifier.weight(1f).fillMaxHeight()) {
                    // No chat open: the chat's ground and the design's empty
                    // state (docs/design.md, Empty states), no words.
                    open?.let { chat(it, false) } ?: Box(Modifier.fillMaxSize().background(talkColours.ground).testTag("no-chat"), contentAlignment = Alignment.Center) {
                        Icon(painterResource(R.drawable.ic_chats), null, Modifier.size(48.dp), tint = talkColours.muted)
                    }
                }
            }
        }
    }
}

/** The navigation bar: Chats (with the unread total), Calls, Settings. */
@Composable
private fun NavBar(place: Place, list: ChatListModel, modifier: Modifier, onPlace: (Place) -> Unit) {
    val c = talkColours
    val ui by list.ui.collectAsState()
    val unread = (ui.pinned + ui.rows).filter { !it.room.muted }.sumOf { it.room.unread }
    NavigationBar(modifier.testTag("nav"), containerColor = c.container) {
        for ((p, icons) in listOf(
            Place.Chats to (R.drawable.ic_chats to R.drawable.ic_chats_on),
            Place.Calls to (R.drawable.ic_calls to R.drawable.ic_calls_on),
            Place.Settings to (R.drawable.ic_settings to R.drawable.ic_settings_on),
        )) {
            val on = p == place
            NavigationBarItem(
                selected = on, onClick = { onPlace(p) },
                icon = {
                    androidx.compose.material3.BadgedBox(badge = {
                        if (p == Place.Chats && unread > 0 && !on) androidx.compose.material3.Badge(containerColor = c.accentFill) { Text(unread.toString()) }
                    }) { Icon(painterResource(if (on) icons.second else icons.first), null) }
                },
                label = { Text(stringResource(when (p) { Place.Chats -> R.string.chats; Place.Calls -> R.string.calls; Place.Settings -> R.string.settings }), fontWeight = if (on) FontWeight.Bold else FontWeight.Medium) },
                colors = NavigationBarItemDefaults.colors(
                    indicatorColor = c.indicator, selectedIconColor = c.onIndicator, selectedTextColor = c.text,
                    unselectedIconColor = c.muted, unselectedTextColor = c.muted,
                ),
                modifier = Modifier.testTag("nav:${p.name}"),
            )
        }
    }
}

/**
 * The chat with its attach sheet, camera, photo picker and file picker.
 * Photos come only through the system's photo picker (no permission).
 */
@Composable
private fun ChatHost(
    model: ChatModel, times: Times, pictures: Pictures, list: ChatListModel,
    showBack: Boolean, onBack: () -> Unit, onCall: (Boolean) -> Unit,
) {
    val context = LocalContext.current
    var attaching by remember { mutableStateOf(false) }
    var shot by rememberCameraShot()
    val camera = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture()) { ok ->
        shot?.let { f -> if (ok) model.sendFile(Media.picked(f, "image/jpeg")) else f.delete() }
        shot = null
    }
    fun send(uris: List<Uri>) = uris.forEach { u -> Media.copy(context, u)?.let(model::sendFile) }
    val library = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia()) { send(it) }
    val files = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { send(it) }
    val takePhoto = {
        attaching = false
        val (f, uri) = Media.cameraTarget(context)
        shot = f
        camera.launch(uri)
    }
    ChatScreen(
        model, times, pictures, rooms = { (list.ui.value.pinned + list.ui.value.rows).map { it.room } },
        showBack = showBack, onBack = onBack, onCall = onCall,
        onAttach = { attaching = true }, onCamera = takePhoto,
    )
    if (attaching) {
        AttachSheet(
            onDismiss = { attaching = false }, onCamera = takePhoto,
            onLibrary = { attaching = false; library.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo)) },
            onFiles = { attaching = false; files.launch(arrayOf("*/*")) },
        )
    }
}

/** The call: its model over a new engine, and the system told as it goes. */
@Composable
private fun CallHost(parts: TalkParts, args: CallArgs, pictures: Pictures, onDone: () -> Unit) {
    val context = LocalContext.current
    val (engine, video) = remember(args) { parts.newCall() }
    if (engine is LiveKitEngine) engine.route = Calls::speaker
    val model: CallModel = viewModel(key = "call-${com.danvics.hearth.talk.platform.LocalTalkSession.current}-${args.serial}") {
        CallModel(
            parts.talk, engine, args.roomId, args.name, args.video, args.callId,
            endsUnanswered = parts.talk.room(args.roomId)?.kind == com.danvics.hearth.talk.model.RoomKind.Direct,
            direct = parts.talk.room(args.roomId)?.kind == com.danvics.hearth.talk.model.RoomKind.Direct,
        )
    }
    val ui by model.ui.collectAsState()
    LaunchedEffect(ui.phase) {
        if (ui.phase is com.danvics.hearth.talk.call.CallPhase.Live) Calls.active(context)
    }
    val request by Calls.requests.collectAsState()
    LaunchedEffect(request) {
        if (request == Calls.Request.HangUp) {
            Calls.requests.value = null
            model.hangUp()
        }
    }
    val room = parts.talk.room(args.roomId)
    CallScreen(model, video, room?.let(::pictureKey), { room?.let { pictures.of(it) } }) {
        Calls.ended(context)
        onDone()
    }
}
