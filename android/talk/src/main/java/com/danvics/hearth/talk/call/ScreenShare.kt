package com.danvics.hearth.talk.call

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.hardware.display.DisplayManager
import android.media.projection.MediaProjectionManager
import android.util.DisplayMetrics
import android.view.Display
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalContext
import com.danvics.hearth.talk.platform.Calls
import com.danvics.hearth.talk.ui.unlocked
import io.livekit.android.room.Room
import io.livekit.android.room.participant.VideoTrackPublishOptions
import io.livekit.android.room.track.LocalVideoTrack
import io.livekit.android.room.track.LocalVideoTrackOptions
import io.livekit.android.room.track.ScreenSharePresets
import io.livekit.android.room.track.Track
import io.livekit.android.room.track.TrackPublication
import io.livekit.android.room.track.VideoCaptureParameter
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlin.math.max
import kotlin.math.min

/** What the system's own question gave when the person agreed to share their
 *  screen. Good for one share: the next one asks again. */
fun interface ScreenConsent {
    fun result(): Intent
}

/**
 * The Share screen button: the system asks the person, and their yes goes to
 * the call. A no changes nothing. The question shows only on an unlocked
 * phone.
 */
@Composable
internal fun rememberShareScreen(model: CallModel): () -> Unit {
    val activity = LocalActivity.current
    val projection = LocalContext.current.getSystemService(MediaProjectionManager::class.java)
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { answer ->
        val given = answer.data
        if (answer.resultCode == Activity.RESULT_OK && given != null) model.shareScreen { given }
    }
    return { unlocked(activity) { ask.launch(projection.createScreenCaptureIntent()) } }
}

/**
 * This phone's screen in a LiveKit room, published as the web publishes one
 * (source screen share, 1080p at 15 frames a second), so the others see it
 * as any shared screen and under the same encryption.
 *
 * Android 14 wants this order: the person's yes, a foreground service of the
 * type mediaProjection, then the capture. LiveKit keeps it: its
 * ScreenCaptureService goes into the foreground with Talk's notification
 * before the capture starts, and goes as the capture ends. The system may end
 * the capture at any time (its own Stop, the phone locked). Main thread only.
 */
internal class ScreenShare(private val context: Context, private val room: Room, private val scope: CoroutineScope) {
    private val state = MutableStateFlow(false)
    val on: StateFlow<Boolean> = state.asStateFlow()
    private var shared: LocalVideoTrack? = null
    /** Counts the starts and stops: a start overtaken by either gives up. */
    private var turn = 0
    private var starting = false

    /** Whether the screen is shared now. */
    suspend fun start(consent: ScreenConsent): Boolean {
        stop()
        val mine = ++turn
        val me = room.localParticipant
        me.screenShareTrackCaptureDefaults = LocalVideoTrackOptions(isScreencast = true, captureParams = size())
        me.screenShareTrackPublishDefaults = me.screenShareTrackPublishDefaults.copy(videoEncoding = ScreenSharePresets.H1080_FPS15.encoding)
        starting = true
        // LiveKit's own setScreenShareEnabled, step by step: that one unpublishes
        // by itself when the system ends the capture, and so frees the place
        // (ScreenSlot). It says so from a thread of its own.
        val track = runCatching {
            me.createScreencastTrack(mediaProjectionPermissionResultData = consent.result()) { scope.launch { if (mine == turn) stop() } }
        }.getOrNull()
        val published = track != null && runCatching {
            track.startForegroundService(Calls.SHARING_ID, Calls.sharing(context))
            track.startCapture()
            me.publishVideoTrack(track, VideoTrackPublishOptions(null, me.screenShareTrackPublishDefaults))
        }.getOrDefault(false)
        if (mine == turn) starting = false
        if (!published || mine != turn) {
            track?.let(::drop)
            return false
        }
        shared = track
        state.value = true
        return true
    }

    fun stop() {
        turn++
        starting = false
        val track = shared
        shared = null
        state.value = false
        track?.let(::drop)
    }

    /** LiveKit published the screen anew after mending the connection: one
     *  stopped meanwhile does not come back. */
    fun published(publication: TrackPublication) {
        val track = publication.track as? LocalVideoTrack ?: return
        if (publication.source == Track.Source.SCREEN_SHARE && shared == null && !starting) drop(track)
    }

    /** LiveKit could not publish [track] anew: the screen goes nowhere. */
    fun failed(track: Track) {
        if (track === shared) stop()
    }

    private fun drop(track: LocalVideoTrack) {
        ScreenSlot.keep(track)
        runCatching { room.localParticipant.unpublishTrack(track) }
        runCatching { track.stop() }
        runCatching { track.dispose() }
    }

    /** The screen's own shape, its longer side at most 1920. */
    private fun size(): VideoCaptureParameter {
        val metrics = DisplayMetrics()
        @Suppress("DEPRECATION")
        context.getSystemService(DisplayManager::class.java).getDisplay(Display.DEFAULT_DISPLAY).getRealMetrics(metrics)
        val (longer, shorter) = ScreenSize.fit(metrics.widthPixels, metrics.heightPixels)
        return VideoCaptureParameter(longer, shorter, ScreenSharePresets.H1080_FPS15.capture.maxFps, adaptOutputToDimensions = false)
    }
}

/** How large a shared screen is sent. */
internal object ScreenSize {
    private const val LONGEST = 1920

    /** The longer and the shorter side: the screen's shape, never enlarged,
     *  even numbers as video wants them. */
    fun fit(width: Int, height: Int): Pair<Int, Int> {
        val longer = max(width, height)
        val scale = min(1.0, LONGEST.toDouble() / longer)
        fun even(side: Int) = (side * scale).toInt() / 2 * 2
        return even(longer) to even(min(width, height))
    }
}
