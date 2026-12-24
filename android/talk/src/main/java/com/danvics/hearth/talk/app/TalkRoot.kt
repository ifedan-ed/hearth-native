package com.danvics.hearth.talk.app

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleStartEffect
import com.danvics.hearth.talk.model.CoreTalk
import com.danvics.hearth.talk.model.KeyState
import com.danvics.hearth.talk.model.TalkEvent
import com.danvics.hearth.platform.PinnedShortcuts
import com.danvics.hearth.talk.platform.CallPush
import com.danvics.hearth.talk.platform.ChatShortcuts
import com.danvics.hearth.talk.platform.LockedBlank
import com.danvics.hearth.talk.platform.rememberLocked
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.conflate
import kotlinx.coroutines.flow.filter
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.onStart
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.viewmodel.compose.viewModel
import com.danvics.hearth.app.SessionModel
import com.danvics.hearth.app.SessionState
import com.danvics.hearth.platform.PasskeyPrompt
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import com.danvics.hearth.signin.Handoff
import com.danvics.hearth.signin.SignInModel
import com.danvics.hearth.signin.SignInScreen
import com.danvics.hearth.talk.BuildConfig
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.ui.TalkTheme
import com.danvics.hearth.talk.ui.talkColours

/** How long after the sign-in or start the launcher's shortcuts are
 *  published: never part of the first screen. */
private const val SHORTCUTS_AFTER_MS = 2_000L

/**
 * The app over a real Hearth: Hearth's own sign-in (the shared module's,
 * with Talk's mark) while signed out, then Talk. The session is Hearth's
 * SessionModel: it never signs anyone out by itself. Signed in, Talk is
 * the core's (CoreTalk).
 */
@Composable
fun TalkRoot(core: TalkCore, passkeys: PasskeyPrompt, onServerKept: () -> Unit) {
    val session: SessionModel = viewModel(key = "session-${core.origin}") { SessionModel(core.hearth, core.events) }
    val state by session.session.collectAsState()
    val signedIn = state as? SessionState.SignedIn
    // Over the lock screen (a call rings or is live) only the call shows
    // (LockScreen): the shell draws it; every other screen stays out.
    val locked = rememberLocked()
    TalkTheme(primary = signedIn?.account?.primary.orEmpty()) {
        if (locked && signedIn == null) {
            LockedBlank()
            return@TalkTheme
        }
        when (val s = state) {
            SessionState.SignedOut -> {
                val model: SignInModel = viewModel(key = "signin-${core.origin}") { SignInModel(core.hearth, session) }
                // Hearth signed in on this device to this server: one tap,
                // Hearth confirms, and its one-time code signs Talk in
                // (Handoff). Without Hearth, on another server, or when it
                // fails, the plain sign-in stays.
                val context = LocalContext.current
                // Signed out (by the person, or by Hearth): what Talk holds
                // outside the core goes too (TalkWipe).
                LaunchedEffect(Unit) {
                    core.forgetTalk()
                    withContext(Dispatchers.IO) { TalkWipe.signedOut(context.applicationContext) }
                }
                var hearthName by remember { mutableStateOf<String?>(null) }
                LaunchedEffect(core.origin) { hearthName = withContext(Dispatchers.IO) { Handoff.signedInName(context, core.origin) } }
                val ask = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { r ->
                    r.data?.getStringExtra(Handoff.EXTRA_CODE)?.let(model::handoff)
                }
                SignInScreen(
                    com.danvics.hearth.ui.AppIconLayers(R.drawable.ic_launcher_background, R.drawable.ic_launcher_foreground), model, passkeys,
                    server = core.origin,
                    onServerKept = onServerKept,
                    passkeysOffered = core.origin == BuildConfig.HEARTH_ORIGIN || core.origin == BuildConfig.HEARTH_PUBLIC_ORIGIN,
                    continueAs = hearthName,
                    onContinue = { runCatching { ask.launch(Handoff.ask("talk", core.origin)) } },
                )
            }
            SessionState.UpdateRequired -> Unavailable()
            is SessionState.SignedIn -> {
                // This session's end clears the app's caches (TalkWipe).
                val app = LocalContext.current.applicationContext
                LaunchedEffect(s.epoch) { withContext(Dispatchers.IO) { com.danvics.hearth.platform.AppData.sessionBegan(app) } }
                // One Talk per sign-in (the session's epoch).
                val talk = remember(s.epoch) { core.talk() }
                if (talk == null) Unavailable() else SignedIn(talk, s.account.displayName, s.account.userId, core.origin, passkeys, locked, session::signOut, s.epoch)
            }
        }
    }
}

/**
 * Signed in: the list draws from the store at once while the key opens
 * (open()); the live stream runs while the app is in front. When this
 * device has no key and Hearth keeps no sealed copy, the passkey opens it.
 */
@Composable
private fun SignedIn(talk: CoreTalk, name: String, userId: Long, origin: String, passkeys: PasskeyPrompt, locked: Boolean, onSignOut: () -> Unit, session: Int) {
    val context = LocalContext.current
    var key by remember { mutableStateOf(talk.keyState()) }
    LaunchedEffect(talk) {
        key = runCatching { talk.open() }.getOrDefault(key)
        talk.events.collect { e -> if (e is TalkEvent.KeyChanged) key = e.state }
    }
    // The device's push token goes to Hearth after the sign-in and
    // whenever it changes (CallPush): the one kept, then Firebase's
    // current one (it tells of a later change itself, TalkPushService).
    LaunchedEffect(talk) {
        CallPush.token(context)?.let { CallPush.tokens.value = it }
        launch { com.danvics.hearth.platform.Push.token(context)?.let { CallPush.tokenChanged(context, it) } }
        CallPush.tokens.collect { t -> if (t != null) runCatching { talk.registerPush(t) } }
    }
    // The launcher's shortcuts follow the newest chats: once the first
    // screen has settled, then as the list changes (a burst of changes is
    // one publish: the flow keeps only the newest while one runs).
    LaunchedEffect(talk) {
        delay(SHORTCUTS_AFTER_MS)
        val owner = PinnedShortcuts.owner(origin, userId)
        talk.events.filter { it is TalkEvent.RoomsChanged || it is TalkEvent.RoomChanged }.map { }.onStart { emit(Unit) }.conflate()
            .collect { withContext(Dispatchers.IO) { ChatShortcuts.publish(context.applicationContext, talk, owner) } }
    }
    // Calls ring through a notification: asked for once, by the system.
    com.danvics.hearth.platform.NotificationsAsk(Samples.ASKS)
    LifecycleStartEffect(talk) {
        talk.start()
        onStopOrDispose { talk.stop() }
    }
    if (key == KeyState.NeedsPasskey) {
        if (locked) LockedBlank() else Unlock(talk, passkeys) { key = it }
        return
    }
    val parts = remember(talk) { TalkParts.live(context.applicationContext, talk, name) }
    TalkShell(parts, origin.removePrefix("https://"), locked, onSignOut, session)
}

/** The passkey opens Talk's key (its PRF output, through Credential Manager). */
@Composable
private fun Unlock(talk: CoreTalk, passkeys: PasskeyPrompt, onState: (KeyState) -> Unit) {
    val scope = rememberCoroutineScope()
    var failed by remember { mutableStateOf(false) }
    Column(
        Modifier.fillMaxSize().background(talkColours.page).testTag("talk-unlock"),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center,
    ) {
        Icon(painterResource(R.drawable.ic_key), null, Modifier.size(48.dp), tint = talkColours.muted)
        Button(onClick = {
            scope.launch {
                failed = false
                val answer = runCatching { passkeys.get(talk.passkeyRequest().requestJson) }.getOrNull()
                val prf = answer?.let(Prf::of)
                if (prf == null) {
                    failed = answer != null
                    return@launch
                }
                runCatching { talk.unlockWithPasskey(prf.first, prf.second) }.onSuccess(onState).onFailure { failed = true }
            }
        }, modifier = Modifier.padding(top = 24.dp).testTag("unlock")) { Text(stringResource(R.string.unlock)) }
        if (failed) Text(stringResource(R.string.unlock_failed), color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(top = 12.dp))
    }
}

/** A passkey's answer read for Talk: its credential id and the PRF output. */
internal object Prf {
    /** (credential id in base64url, the PRF's first result) from the
     *  WebAuthn response JSON, or null when the passkey gave no PRF output. */
    fun of(json: String): Pair<String, ByteArray>? {
        val o = org.json.JSONObject(json)
        val first = o.optJSONObject("clientExtensionResults")?.optJSONObject("prf")?.optJSONObject("results")?.optString("first")
        if (first.isNullOrEmpty()) return null
        return o.getString("id") to android.util.Base64.decode(first, android.util.Base64.URL_SAFE or android.util.Base64.NO_WRAP or android.util.Base64.NO_PADDING)
    }
}

/** Talk cannot run here yet. */
@Composable
private fun Unavailable() {
    Box(Modifier.fillMaxSize().background(talkColours.page).testTag("talk-unavailable"), contentAlignment = Alignment.Center) {
        Text(stringResource(R.string.talk_unavailable), color = talkColours.muted)
    }
}
