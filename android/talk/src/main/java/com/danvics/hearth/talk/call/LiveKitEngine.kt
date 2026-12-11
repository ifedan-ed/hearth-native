package com.danvics.hearth.talk.call

import android.content.Context
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.viewinterop.AndroidView
import com.danvics.hearth.talk.model.CallJoin
import io.livekit.android.LiveKit
import io.livekit.android.LiveKitOverrides
import io.livekit.android.AudioOptions
import io.livekit.android.RoomOptions
import io.livekit.android.audio.NoAudioHandler
import io.livekit.android.e2ee.BaseKeyProvider
import io.livekit.android.e2ee.E2EEOptions
import io.livekit.android.events.RoomEvent
import io.livekit.android.events.collect
import io.livekit.android.renderer.TextureViewRenderer
import io.livekit.android.room.Room
import io.livekit.android.room.track.CameraPosition
import io.livekit.android.room.track.LocalVideoTrack
import io.livekit.android.room.track.Track
import io.livekit.android.room.track.VideoTrack
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withTimeoutOrNull
import livekit.org.webrtc.RTCStatsReport
import kotlin.coroutines.resume

/**
 * A call over LiveKit (Hearth's calls are LiveKit rooms; docs/plans/
 * talk-core.md, Calls). The frames are end-to-end encrypted with the
 * call's key from the core, given to LiveKit as the raw shared key (its
 * 32 bytes, not a string) with LiveKit's own ratchet salt
 * ("LKFrameEncryptionKey"), as the web's calls are, so app and web callers
 * hear each other.
 *
 * Audio routing is the system's call service's (ConnectionService, through
 * the Connection's audio route), so LiveKit's own audio handling is off.
 */
class LiveKitEngine(context: Context) : CallEngine, CallVideo {
    private val app = context.applicationContext
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    // LiveKit's key provider is made by WebRTC's native library, which
    // LiveKit loads in LiveKit.create; the provider is needed before that
    // (it goes into the room's options), so the library is loaded first.
    // Without this the first call ended the app (UnsatisfiedLinkError in
    // FrameCryptorFactory, builds 1 and 2).
    private val keys = run {
        LiveKit.init(app)
        BaseKeyProvider(ratchetSalt = "LKFrameEncryptionKey", enableSharedKey = true)
    }
    private val room: Room = LiveKit.create(
        app,
        RoomOptions(adaptiveStream = true, dynacast = true, e2eeOptions = E2EEOptions(keyProvider = keys)),
        LiveKitOverrides(audioOptions = AudioOptions(audioHandler = NoAudioHandler())),
    )
    private val remote = MutableStateFlow<VideoTrack?>(null)
    private val local = MutableStateFlow<LocalVideoTrack?>(null)
    private val hasRemote = MutableStateFlow(false)
    override val remoteVideo: StateFlow<Boolean> = hasRemote.asStateFlow()
    private val others = MutableStateFlow<List<CallPerson>>(emptyList())
    override val people: StateFlow<List<CallPerson>> = others.asStateFlow()
    /** Each other person's camera by LiveKit identity (the grid's tiles). */
    private val cameras = MutableStateFlow<Map<String, VideoTrack>>(emptyMap())
    private val mending = MutableStateFlow(false)
    override val reconnecting: StateFlow<Boolean> = mending.asStateFlow()

    /** Set by the screen's owner: told when the speaker should change
     *  (the Connection's audio route). */
    var route: (speaker: Boolean) -> Unit = {}

    override var onLost: () -> Unit = {}
    /** [leave] was asked: the disconnect that follows is not a loss. */
    private var leaving = false

    override suspend fun connect(join: CallJoin, video: Boolean) {
        keys.rtcKeyProvider.setSharedKey(join.keyIndex, join.key)
        scope.launch {
            room.events.collect { e ->
                when (e) {
                    is RoomEvent.TrackSubscribed, is RoomEvent.TrackUnsubscribed, is RoomEvent.ParticipantDisconnected,
                    is RoomEvent.ParticipantConnected, is RoomEvent.TrackMuted, is RoomEvent.TrackUnmuted,
                    is RoomEvent.ActiveSpeakersChanged, is RoomEvent.ParticipantNameChanged -> findRemote()
                    is RoomEvent.Reconnecting -> mending.value = true
                    is RoomEvent.Reconnected -> mending.value = false
                    // LiveKit mends a broken connection itself and says
                    // Disconnected only when it gave up (or the room
                    // closed, or the person joined elsewhere).
                    is RoomEvent.Disconnected -> {
                        mending.value = false
                        if (!leaving) onLost()
                    }
                    else -> Unit
                }
            }
        }
        room.connect(join.url, join.token)
        room.localParticipant.setMicrophoneEnabled(true)
        if (video) setCameraNow(true)
        findRemote()
    }

    /** Everyone else and their cameras; the first camera coming is the
     *  one a call of two shows full screen. */
    private fun findRemote() {
        val camera = { p: io.livekit.android.room.participant.Participant ->
            p.videoTrackPublications.firstOrNull { (pub, _) -> pub.source == Track.Source.CAMERA && !pub.muted }?.second as? VideoTrack
        }
        val list = room.remoteParticipants.values.toList()
        cameras.value = list.mapNotNull { p -> camera(p)?.let { (p.identity?.value ?: "") to it } }.toMap()
        others.value = list.map { p ->
            val id = p.identity?.value ?: ""
            CallPerson(id, p.name?.takeIf { it.isNotBlank() } ?: id, id in cameras.value, p.isSpeaking, p.lastSpokeAt)
        }
        val track = list.firstNotNullOfOrNull(camera)
        remote.value = track
        hasRemote.value = track != null
    }

    /**
     * What came in so far: the bytes of both of LiveKit's connections
     * (the others' media, and the server's reports on what this phone
     * sends), so the others' network failing is not taken for this
     * phone's. Null while nothing is expected: nobody else, or nobody
     * sending and nothing sent.
     */
    override suspend fun receivedBytes(): Long? {
        val others = room.remoteParticipants.values
        if (others.isEmpty()) return null
        val sending = others.any { p -> p.trackPublications.values.any { it.subscribed && !it.muted } }
        if (!sending && !room.localParticipant.isMicrophoneEnabled) return null
        suspend fun bytesOf(get: (livekit.org.webrtc.RTCStatsCollectorCallback) -> Unit): Long =
            withTimeoutOrNull(1_000) {
                suspendCancellableCoroutine<RTCStatsReport> { c -> get { r -> if (c.isActive) c.resume(r) } }
            }?.statsMap?.values?.sumOf { s ->
                if (s.type == "transport" || s.type == "inbound-rtp") (s.members["bytesReceived"] as? Number)?.toLong() ?: 0L else 0L
            } ?: 0L
        return bytesOf(room::getSubscriberRTCStats) + bytesOf(room::getPublisherRTCStats)
    }

    private suspend fun setCameraNow(on: Boolean) {
        room.localParticipant.setCameraEnabled(on)
        local.value = if (on) room.localParticipant.getTrackPublication(Track.Source.CAMERA)?.track as? LocalVideoTrack else null
    }

    override fun setMicrophone(on: Boolean) {
        scope.launch { room.localParticipant.setMicrophoneEnabled(on) }
    }

    override fun setCamera(on: Boolean) {
        scope.launch { setCameraNow(on) }
    }

    override fun flipCamera() {
        val track = local.value ?: return
        val front = track.options.position != CameraPosition.BACK
        track.switchCamera(position = if (front) CameraPosition.BACK else CameraPosition.FRONT)
    }

    override fun setSpeaker(on: Boolean) = route(on)

    override fun rekey(key: ByteArray, index: Int) {
        keys.rtcKeyProvider.setSharedKey(index, key)
    }

    override suspend fun leave() {
        leaving = true
        room.disconnect()
        room.release()
        scope.cancel()
    }

    @Composable
    override fun Remote(modifier: Modifier) {
        val track by remote.collectAsState()
        track?.let { Renderer(it, modifier) }
    }

    @Composable
    override fun Person(id: String, modifier: Modifier) {
        val all by cameras.collectAsState()
        all[id]?.let { Renderer(it, modifier) }
    }

    @Composable
    override fun Self(modifier: Modifier) {
        val track by local.collectAsState()
        track?.let { Renderer(it, modifier) }
    }

    /** A LiveKit track drawn into a TextureView (it clips to the tile's corners). */
    @Composable
    private fun Renderer(track: VideoTrack, modifier: Modifier) {
        val view = androidx.compose.runtime.remember(track) { TextureViewRenderer(app).also { room.initVideoRenderer(it) } }
        DisposableEffect(track) {
            track.addRenderer(view)
            onDispose {
                track.removeRenderer(view)
                view.release()
            }
        }
        AndroidView({ view }, modifier)
    }
}
