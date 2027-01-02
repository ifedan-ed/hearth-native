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
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.lifecycle.viewmodel.compose.viewModel
import com.danvics.hearth.platform.rememberCameraShot
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.attach.AttachSheet
import com.danvics.hearth.talk.call.CallAtTheEar
import com.danvics.hearth.talk.call.CallScreen
import com.danvics.hearth.talk.call.rememberCallDevices
import com.danvics.hearth.talk.chat.ChatModel
import com.danvics.hearth.talk.chat.ChatScreen
import com.danvics.hearth.talk.list.CallsScreen
import com.danvics.hearth.talk.list.ChatListModel
import com.danvics.hearth.talk.list.ChatListScreen
import com.danvics.hearth.talk.list.ChooseChatScreen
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
import com.danvics.hearth.talk.platform.Shares
import com.danvics.hearth.talk.settings.SettingsScreen
import com.danvics.hearth.talk.ui.rememberAsk
import com.danvics.hearth.talk.ui.talkColours
import java.time.ZoneId

/** Width from which the list and the open chat stand side by side: the
 *  list's 380 dp and 400 dp for a chat's header and composer. Narrower
 *  (a 7-inch tablet upright, 600 dp), the chat opens over the list as on
 *  a phone: beside it, it was too narrow for both (Play's screenshots,
 *  2026-12-03). */
private val WIDE = 780.dp

/** The three places of the navigation bar. */
enum class Place { Chats, Calls, Settings }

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
    val list: ChatListModel = viewModel(key = "list-$session") {
        val app = context.applicationContext
        ChatListModel(talk, times) { rooms, before ->
            com.danvics.hearth.talk.platform.ChatNotifications.clearRead(app, rooms, before)
        }
    }
    val pictures = remember(talk) { Pictures { r -> talk.picture(r.id) } }
    var place by rememberSaveable { mutableStateOf(Place.Chats) }
    var open by rememberSaveable { mutableStateOf<Long?>(null) }
    var newChat by rememberSaveable { mutableStateOf(false) }
    val call by OnCall.call.collectAsState()
    val mayDial by OnCall.mayDial.collectAsState()
    // Calls run on what the screens do, and go on without them.
    DisposableEffect(parts) {
        OnCall.signedIn(parts)
        onDispose {}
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
    // New chat from the launcher.
    val asked by com.danvics.hearth.talk.platform.ChatShortcuts.newChat.collectAsState()
    LaunchedEffect(asked) {
        if (asked) {
            place = Place.Chats
            newChat = true
            com.danvics.hearth.talk.platform.ChatShortcuts.newChat.value = false
        }
    }
    val startCall = { roomId: Long, name: String, video: Boolean -> OnCall.dial(context, roomId, name, video) }

    call?.let {
        CallHost(parts, it, pictures)
        return
    }
    // The lock screen up and no call on the screen: the ringing call, or
    // nothing of the account.
    val system by Calls.connection.collectAsState()
    val ringing = system?.takeIf { it.state == android.telecom.Connection.STATE_RINGING }
    when (LockScreen.view(locked, onCall = false, ringing = ringing != null)) {
        LockScreen.View.Ringing -> ringing?.let { c ->
            val ring = @Composable { RingingScreen(c.name, c.video, onAnswer = { Calls.answer(context, c) }, onDecline = c::onReject) }
            if (locked) {
                ring()
                return
            }
            // Not locked: over whatever is open, its sheets and the keyboard
            // too, which is all there again after a call not taken.
            Dialog(onDismissRequest = {}, DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) { ring() }
        }
        LockScreen.View.Nothing -> {
            LockedBlank()
            return
        }
        LockScreen.View.App, LockScreen.View.Call -> Unit
    }
    // Shared from another app: its chat is chosen first, then ChatHost
    // takes it.
    val shares: Shares = viewModel()
    val shared by shares.waiting.collectAsState()
    shared?.takeIf { it.to == null }?.let { s ->
        val drop = { shares.waiting.value = null }
        BackHandler(onBack = drop)
        ChooseChatScreen(s, list, pictures, onBack = drop) { room ->
            shares.waiting.value = s.copy(to = room.id)
            open = room.id
            place = Place.Chats
            newChat = false
        }
        return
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
                com.danvics.hearth.talk.platform.MissedCalls.clear(context, id)
                onPauseOrDispose {
                    if (com.danvics.hearth.talk.platform.ChatNotifications.onScreen == id) com.danvics.hearth.talk.platform.ChatNotifications.onScreen = null
                }
            }
            BackHandler(enabled = showBack) { open = null }
            ChatHost(model, times, pictures, list, shares, showBack, mayDial, onBack = { open = null }) { video ->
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
                    Place.Calls -> CallsScreen(list, pictures, bar, mayDial, { r, video -> startCall(r.id, r.name, video) }) { r ->
                        r.call?.let { c -> OnCall.join(context, r.id, r.name, c.video, c.id) }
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
 * What another app shared to this chat ([shares]) goes the same way: its
 * files as picked ones do, its words into the field.
 */
@Composable
private fun ChatHost(
    model: ChatModel, times: Times, pictures: Pictures, list: ChatListModel, shares: Shares,
    showBack: Boolean, mayDial: Boolean, onBack: () -> Unit, onCall: (Boolean) -> Unit,
) {
    val context = LocalContext.current
    var attaching by remember { mutableStateOf(false) }
    var shot by rememberCameraShot()
    val camera = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture()) { ok ->
        shot?.let { f -> if (ok) model.sendFiles { listOf(Media.picked(f, "image/jpeg")) } else f.delete() }
        shot = null
    }
    val app = context.applicationContext
    // One that cannot be read is said (no reason known); the others go.
    fun send(uris: List<Uri>) = model.sendFiles { uris.mapNotNull { uri -> Media.copy(app, uri).also { if (it == null) model.say("") } } }
    val shared by shares.waiting.collectAsState()
    LaunchedEffect(shared, model) {
        val s = shared?.takeIf { it.to == model.roomId } ?: return@LaunchedEffect
        shares.waiting.value = null
        model.shared(s.text)
        if (s.files.isNotEmpty()) send(s.files)
    }
    val library = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia()) { send(it) }
    val files = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { send(it) }
    // The camera app itself needs no permission, but Android refuses it to
    // an app that names the camera for calls and was not allowed it.
    val noCamera = stringResource(R.string.no_camera)
    val takePhoto = rememberAsk(Manifest.permission.CAMERA) {
        val (f, uri) = Media.cameraTarget(context)
        shot = f
        runCatching { camera.launch(uri) }.onFailure {
            shot = null
            model.say(noCamera)
        }
    }
    ChatScreen(
        model, times, pictures, rooms = { (list.ui.value.pinned + list.ui.value.rows).map { it.room } },
        showBack = showBack, onBack = onBack, mayDial = mayDial, onCall = onCall,
        onAttach = { attaching = true }, onCamera = takePhoto,
    )
    if (attaching) {
        AttachSheet(
            onDismiss = { attaching = false }, onCamera = { attaching = false; takePhoto() },
            onLibrary = { attaching = false; library.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo)) },
            onFiles = { attaching = false; files.launch(arrayOf("*/*")) },
        )
    }
}

/** The call on the screen ([OnCall] holds it). */
@Composable
private fun CallHost(parts: TalkParts, call: LiveCall, pictures: Pictures) {
    val room = parts.talk.room(call.args.roomId)
    val devices = rememberCallDevices(call)
    CallAtTheEar(call.model)
    CallScreen(call.model, call.video, devices, room?.let(::pictureKey), { room?.let { pictures.of(it) } }, onResume = Calls::resume)
}
