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
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleStartEffect
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.talk.call.LiveKitEngine
import com.danvics.hearth.talk.model.CoreTalk
import com.danvics.hearth.talk.model.KeyState
import com.danvics.hearth.talk.model.TalkEvent
import com.danvics.hearth.talk.platform.CallPush
import com.danvics.hearth.talk.platform.LockedBlank
import com.danvics.hearth.talk.platform.rememberLocked
import com.danvics.hearth.talk.platform.Media
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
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
import com.danvics.hearth.platform.PasskeyUnavailable
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import com.danvics.hearth.signin.AssetLinks
import com.danvics.hearth.signin.Handoff
import com.danvics.hearth.signin.SignInModel
import com.danvics.hearth.signin.SignInScreen
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.ui.TalkTheme
import com.danvics.hearth.talk.ui.talkColours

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
                val model: SignInModel = viewModel(key = "signin-${core.origin}") { SignInModel(core.hearth, session, "talk") }
                // Hearth signed in on this device to this server: one tap,
                // Hearth confirms, and its one-time code signs Talk in
                // (Handoff). Without Hearth, on another server, or when it
                // fails, the plain sign-in stays.
                val context = LocalContext.current
                // Signed out (by the person, or by Hearth): what Talk holds
                // outside the core goes too (TalkWipe).
                LaunchedEffect(Unit) { withContext(Dispatchers.IO) { TalkWipe.signedOut(context.applicationContext) } }
                var hearthName by remember { mutableStateOf<String?>(null) }
                LaunchedEffect(core.origin) { hearthName = withContext(Dispatchers.IO) { Handoff.signedInName(context, core.origin) } }
                val ask = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { r ->
                    r.data?.getStringExtra(Handoff.EXTRA_CODE)?.let(model::handoff)
                }
                SignInScreen(
                    com.danvics.hearth.ui.AppIconLayers(R.drawable.ic_launcher_background, R.drawable.ic_launcher_foreground), model, passkeys,
                    server = core.origin,
                    onServerKept = onServerKept,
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
                val talk = remember(s.epoch) {
                    try {
                        CoreTalk.of(core.hearth)
                    } catch (e: CoreException) {
                        null
                    }
                }
                if (talk == null) Unavailable() else SignedIn(talk, s.account.displayName, core.origin, passkeys, locked, session::signOut, s.epoch)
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
private fun SignedIn(talk: CoreTalk, name: String, origin: String, passkeys: PasskeyPrompt, locked: Boolean, onSignOut: () -> Unit, session: Int) {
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
    // Calls ring through a notification: asked for once, by the system.
    com.danvics.hearth.platform.NotificationsAsk(Samples.ASKS)
    LifecycleStartEffect(talk) {
        talk.start()
        onStopOrDispose { talk.stop() }
    }
    if (key == KeyState.NeedsPasskey) {
        if (locked) LockedBlank() else Unlock(talk, passkeys, origin, onSignOut) { key = it }
        return
    }
    val parts = remember(talk) {
        TalkParts(
            talk, name, null,
            newCall = { LiveKitEngine(context).let { it to it } },
            recognizer = com.danvics.hearth.talk.platform.DeviceRecognizer(context.applicationContext),
        )
    }
    TalkShell(parts, origin.removePrefix("https://"), locked, onSignOut, session)
}

/**
 * The passkey opens Talk's key (its PRF output, through Credential
 * Manager). That secret comes only to an app the server's assetlinks.json
 * names on a device with a passkey provider, and the browser never hands it
 * on; elsewhere the person is told so, with Talk on the web, where the same
 * passkey opens it, and Sign out.
 */
@Composable
private fun Unlock(talk: CoreTalk, passkeys: PasskeyPrompt, origin: String, onSignOut: () -> Unit, onState: (KeyState) -> Unit) {
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    val uri = LocalUriHandler.current
    var failed by remember { mutableStateOf(false) }
    // null until the server's file is read.
    var here by remember { mutableStateOf<Boolean?>(null) }
    LaunchedEffect(origin) { here = withContext(Dispatchers.IO) { AssetLinks.letsIn(context.applicationContext, origin) } }
    Column(
        Modifier.fillMaxSize().background(talkColours.page).testTag("talk-unlock"),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center,
    ) {
        Icon(painterResource(R.drawable.ic_key), null, Modifier.size(48.dp), tint = talkColours.muted)
        if (here == false) {
            Text(stringResource(R.string.unlock_in_browser), modifier = Modifier.padding(top = 24.dp, start = 24.dp, end = 24.dp), textAlign = TextAlign.Center)
            Button(onClick = { runCatching { uri.openUri("$origin/talk") } }, modifier = Modifier.padding(top = 24.dp).testTag("unlock-browser")) {
                Text(stringResource(R.string.open_in_browser))
            }
        }
        if (here == true) Button(onClick = {
            scope.launch {
                failed = false
                val answer = try {
                    passkeys.get(talk.passkeyRequest().requestJson)
                } catch (e: PasskeyUnavailable) {
                    here = false
                    return@launch
                } catch (e: CoreException) {
                    failed = true
                    return@launch
                }
                val prf = answer?.let(Prf::of)
                if (prf == null) {
                    failed = answer != null
                    return@launch
                }
                runCatching { talk.unlockWithPasskey(prf.first, prf.second) }.onSuccess(onState).onFailure { failed = true }
            }
        }, modifier = Modifier.padding(top = 24.dp).testTag("unlock")) { Text(stringResource(R.string.unlock)) }
        if (failed) Text(stringResource(R.string.unlock_failed), color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(top = 12.dp))
        if (here != null) TextButton(onClick = onSignOut, modifier = Modifier.padding(top = 12.dp).testTag("unlock-sign-out")) { Text(stringResource(R.string.sign_out)) }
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
