package com.danvics.hearth.talk.call

import android.Manifest
import android.os.PowerManager
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.lifecycle.compose.LifecycleResumeEffect
import com.danvics.hearth.talk.app.LiveCall
import com.danvics.hearth.talk.platform.Calls
import com.danvics.hearth.talk.ui.allowed
import com.danvics.hearth.talk.ui.rememberAsk
import com.danvics.hearth.talk.ui.unlocked

/** The call screen's microphone and camera buttons, which ask the person
 *  first where they were never allowed, and Share screen, which always asks. */
class CallDevices(val microphone: () -> Unit, val camera: () -> Unit, val screen: () -> Unit)

/**
 * The microphone, and the camera in a video call, asked for once as the
 * call starts or is answered. The call goes on meanwhile, muted and with
 * the camera off; each comes on as it is allowed. Refused, the call stays,
 * and its button asks again.
 */
@Composable
fun rememberCallDevices(call: LiveCall): CallDevices {
    val context = LocalContext.current
    val activity = LocalActivity.current
    val model = call.model
    val ui by model.ui.collectAsState()
    val both = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { given ->
        if (given[Manifest.permission.RECORD_AUDIO] == true) model.setMicrophone(true)
        if (given[Manifest.permission.CAMERA] == true) model.setCamera(true)
        Calls.refresh()
    }
    LaunchedEffect(call) {
        if (call.asked) return@LaunchedEffect
        call.asked = true
        val missing = listOfNotNull(Manifest.permission.RECORD_AUDIO, Manifest.permission.CAMERA.takeIf { call.args.video })
            .filterNot { allowed(context, it) }
        if (missing.isNotEmpty()) unlocked(activity) { both.launch(missing.toTypedArray()) }
    }
    // What the call's service holds follows what is in use, named again
    // while Talk is in front (CallService).
    LifecycleResumeEffect(ui.camera, ui.microphone) {
        Calls.refresh()
        onPauseOrDispose {}
    }
    val microphone = rememberAsk(Manifest.permission.RECORD_AUDIO) { model.toggleMicrophone() }
    val camera = rememberAsk(Manifest.permission.CAMERA) { model.toggleCamera() }
    val screen = rememberShareScreen(model)
    return CallDevices(
        microphone = { if (ui.microphone) model.toggleMicrophone() else microphone() },
        camera = { if (ui.camera) model.toggleCamera() else camera() },
        screen = { if (ui.sharing) model.stopSharing() else screen() },
    )
}

/**
 * The screen during a call: off while the phone is at the ear (the sound in
 * the earpiece and no picture on the screen), so a cheek presses nothing;
 * on for as long as there is a picture to look at, the whiteboard is open
 * or this screen is shared.
 */
@Composable
fun CallAtTheEar(model: CallModel) {
    val context = LocalContext.current
    val view = LocalView.current
    val ui by model.ui.collectAsState()
    val remote by model.remoteVideo.collectAsState()
    val board by model.board.ui.collectAsState()
    val on = ui.phase !is CallPhase.Ended
    val picture = on && (ui.camera || remote || board.open || ui.sharing)
    DisposableEffect(picture) {
        view.keepScreenOn = picture
        onDispose { view.keepScreenOn = false }
    }
    val ear = on && !picture && ui.audio?.route == CallRoute.Earpiece
    LifecycleResumeEffect(ear) {
        val power = context.getSystemService(PowerManager::class.java)
        val lock = if (ear && power?.isWakeLockLevelSupported(PowerManager.PROXIMITY_SCREEN_OFF_WAKE_LOCK) == true) {
            // An hour and more of call: let go with the call, never by time.
            //noinspection WakelockTimeout
            power.newWakeLock(PowerManager.PROXIMITY_SCREEN_OFF_WAKE_LOCK, "talk:ear").apply { setReferenceCounted(false); acquire() }
        } else null
        // Still at the ear as the call ends: the screen waits until it is not.
        onPauseOrDispose { lock?.takeIf { it.isHeld }?.release(PowerManager.RELEASE_FLAG_WAIT_FOR_NO_PROXIMITY) }
    }
}
