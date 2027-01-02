package com.danvics.hearth.talk.call

import android.content.Context
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.viewinterop.AndroidView
import com.danvics.hearth.talk.BuildConfig
import com.danvics.hearth.talk.model.CallJoin
import io.livekit.android.LiveKit
import io.livekit.android.LiveKitOverrides
import io.livekit.android.AudioOptions
import io.livekit.android.RoomOptions
import io.livekit.android.room.participant.AudioTrackPublishDefaults
import io.livekit.android.audio.NoAudioHandler
import io.livekit.android.e2ee.BaseKeyProvider
import io.livekit.android.e2ee.E2EEOptions
import io.livekit.android.events.RoomEvent
import io.livekit.android.events.collect
import io.livekit.android.renderer.TextureViewRenderer
import io.livekit.android.room.Room
import io.livekit.android.room.network.DefaultReconnectPolicy
import io.livekit.android.room.participant.Participant
import io.livekit.android.room.track.CameraPosition
import io.livekit.android.room.track.LocalVideoTrack
import io.livekit.android.room.track.Track
import io.livekit.android.room.track.VideoTrack
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withTimeoutOrNull
import livekit.org.webrtc.RTCStatsReport
import kotlin.coroutines.resume
import kotlin.time.Duration.Companion.seconds

// Keep the quick Wi-Fi to mobile handoff. After that, a restored network
// should not sit idle through a five-second wait. Spread the SDK's 30
// attempts over nearly a minute, even when offline attempts fail instantly.
internal val callReconnectPolicy = DefaultReconnectPolicy(
    retryDelays = DefaultReconnectPolicy.DEFAULT_RETRY_DELAYS.take(7) +
        List(15) { 2.seconds } + List(8) { 3.seconds },
)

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
 *
 * The call's data channel brings Hearth's word that the breakout plan
 * changed, a host's broadcast and the room's whiteboard (CallModel), and
 * takes the whiteboard's changes made here; a
 * move to a breakout room is the same room object connected anew with the
 * room's token, the key unchanged.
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
        // No ratcheting, as on the web and the iPhone: every key comes from a
        // notice. With LiveKit's default of 16 tries, each frame that did not
        // open cost about 20 ms a try, on the thread the call's figures wait
        // for too, and the app froze (Maintainer's web call of 2027-01-01).
        BaseKeyProvider(ratchetSalt = "LKFrameEncryptionKey", ratchetWindowSize = 0, enableSharedKey = true)
    }
    // Speech without RED: LiveKit cannot strip RED from encrypted
    // audio, so a browser that takes plain audio alone heard nothing from a phone
    // (an iPhone, Maintainer's call of 2026-12-13; this client sent RED the
    // same way). The web's client leaves RED out under frame encryption,
    // and Hearth's LiveKit now refuses it.
    private val room: Room = LiveKit.create(
        app,
        RoomOptions(
            reconnectPolicy = callReconnectPolicy,
            adaptiveStream = true, dynacast = true, e2eeOptions = E2EEOptions(keyProvider = keys),
            audioTrackPublishDefaults = AudioTrackPublishDefaults(red = false),
        ),
        // The microphone is not started ahead of the track (LiveKit's default):
        // its thread could bring sound while WebRTC was still setting up the
        // recording, and that ended the app as the call began (now and then).
        LiveKitOverrides(audioOptions = AudioOptions(audioHandler = NoAudioHandler(), disableAudioPrewarming = true)),
    )
    private val screen = ScreenShare(app, room, scope)
    override val sharing: StateFlow<Boolean> get() = screen.on
    private val remote = MutableStateFlow<VideoTrack?>(null)
    /** The full-screen picture is a shared screen (its description says so). */
    private val remoteIsScreen = MutableStateFlow(false)
    private val theirScreens = MutableStateFlow<Set<String>>(emptySet())
    override val shares: StateFlow<Set<String>> = theirScreens.asStateFlow()
    private val local = MutableStateFlow<LocalVideoTrack?>(null)
    private val hasRemote = MutableStateFlow(false)
    override val remoteVideo: StateFlow<Boolean> = hasRemote.asStateFlow()
    private val others = MutableStateFlow<List<CallPerson>>(emptyList())
    override val people: StateFlow<List<CallPerson>> = others.asStateFlow()
    /** Each other person's camera by LiveKit identity (the grid's tiles). */
    private val cameras = MutableStateFlow<Map<String, VideoTrack>>(emptyMap())
    private val mending = MutableStateFlow(false)
    override val reconnecting: StateFlow<Boolean> = mending.asStateFlow()
    private val packets = MutableSharedFlow<CallPacket>(extraBufferCapacity = 64)
    override val received: SharedFlow<CallPacket> = packets
    /** The microphone and camera as last chosen, for a move to another room. */
    private var microphoneOn = true
    private var cameraOn = false
    // Until the room opens, controls change what will be published.
    private var ready = false

    /** On hold: the microphone and the camera stay off meanwhile. */
    private var held = false

    override var onLost: () -> Unit = {}
    /** [leave] was asked: the disconnect that follows is not a loss. */
    private var leaving = false
    /** Disconnects [move] made and the room has not reported yet: they
     *  are not a loss either (a breakout move would otherwise end the call). */
    private var moves = 0

    override suspend fun connect(join: CallJoin, microphone: Boolean, video: Boolean) {
        microphoneOn = microphone
        cameraOn = video
        keys.rtcKeyProvider.setSharedKey(join.keyIndex, join.key)
        scope.launch {
            room.events.collect { e ->
                when (e) {
                    is RoomEvent.TrackUnsubscribed -> {
                        dropCryptor(e.track, e.publications, e.participant)
                        findRemote()
                    }
                    is RoomEvent.TrackSubscribed, is RoomEvent.ParticipantDisconnected,
                    is RoomEvent.ParticipantConnected, is RoomEvent.TrackMuted, is RoomEvent.TrackUnmuted,
                    is RoomEvent.ActiveSpeakersChanged, is RoomEvent.ParticipantNameChanged -> findRemote()
                    is RoomEvent.TrackPublished -> if (e.participant === room.localParticipant) screen.published(e.publication) else findRemote()
                    is RoomEvent.TrackPublicationFailed -> screen.failed(e.track)
                    is RoomEvent.Reconnecting -> mending.value = true
                    is RoomEvent.Reconnected -> mending.value = false
                    // LiveKit mends a broken connection itself and says
                    // Disconnected only when it gave up (or the room
                    // closed, or the person joined elsewhere).
                    is RoomEvent.Disconnected -> {
                        mending.value = false
                        when {
                            // A move's own disconnect from the room it leaves.
                            moves > 0 -> moves--
                            !leaving -> onLost()
                        }
                    }
                    // Not e.participant: that is null for everyone in an
                    // encrypted call, and for someone not listed yet.
                    is RoomEvent.DataReceived -> e.topic?.let { packets.tryEmit(CallPacket(it, e.data, e.participantIdentity.ifEmpty { null })) }
                    else -> Unit
                }
            }
        }
        enter(join.url, join.token)
    }

    /** Connects the room to one of the call's LiveKit rooms. */
    private suspend fun enter(url: String, token: String) {
        room.connect(url, token)
        currentCoroutineContext().ensureActive()
        if (leaving) return
        e2ee = room.e2eeManager
        ready = true
        // Published only once it may record: a track published without the
        // person's permission stays silent when the permission comes.
        if (microphoneOn && !held) microphone(true)
        currentCoroutineContext().ensureActive()
        if (leaving) return
        if (cameraOn && !held && !camera(true)) onCameraFailed()
        findRemote()
    }

    override suspend fun move(url: String, token: String) {
        ready = false
        moves++
        // The people in the next room were not the ones shared with, and
        // Android's consent is for one capture.
        screen.stop()
        dropCryptors()
        room.disconnect()
        local.value = null
        enter(url, token)
    }

    override suspend fun send(data: ByteArray, topic: String, to: String?) {
        room.localParticipant.publishData(data, topic = topic, identities = to?.let { listOf(Participant.Identity(it)) })
    }

    override fun first(asker: String): Boolean {
        val me = room.localParticipant
        val mine = me.joinedAt ?: return false
        val name = me.identity?.value ?: return false
        return room.remoteParticipants.values.none { p ->
            val id = p.identity?.value ?: ""
            val theirs = p.joinedAt ?: Long.MAX_VALUE
            id != asker && (theirs < mine || (theirs == mine && id < name))
        }
    }

    /** Everyone else and their pictures; the first coming is the one a
     *  call of two shows full screen. A person sharing their screen (the
     *  web's Share screen) shows the screen in place of their camera: the
     *  camera alone was taken before, so a screen shared from the web
     *  never showed on the phone. */
    private fun findRemote() {
        val camera = { p: io.livekit.android.room.participant.Participant ->
            fun from(source: Track.Source) =
                p.videoTrackPublications.firstOrNull { (pub, _) -> pub.source == source && !pub.muted }?.second as? VideoTrack
            from(Track.Source.SCREEN_SHARE) ?: from(Track.Source.CAMERA)
        }
        val list = room.remoteParticipants.values.toList()
        cameras.value = list.mapNotNull { p -> camera(p)?.let { (p.identity?.value ?: "") to it } }.toMap()
        others.value = list.map { p ->
            val id = p.identity?.value ?: ""
            CallPerson(id, p.name?.takeIf { it.isNotBlank() } ?: id, id in cameras.value, p.isSpeaking, p.lastSpokeAt)
        }
        theirScreens.value = list.flatMap { p -> p.trackPublications.values.filter { it.source == Track.Source.SCREEN_SHARE }.map { it.sid } }.toSet()
        val track = list.firstNotNullOfOrNull(camera)
        remote.value = track
        remoteIsScreen.value = track != null && list.any { p -> p.videoTrackPublications.any { (pub, t) -> t === track && pub.source == Track.Source.SCREEN_SHARE } }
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
        suspend fun report(get: (livekit.org.webrtc.RTCStatsCollectorCallback) -> Unit) =
            withTimeoutOrNull(1_000) {
                suspendCancellableCoroutine<RTCStatsReport> { c -> get { r -> if (c.isActive) c.resume(r) } }
            }?.statsMap?.values.orEmpty()
        fun bytes(s: livekit.org.webrtc.RTCStats) = (s.members["bytesReceived"] as? Number)?.toLong() ?: 0L
        val subscriber = report(room::getSubscriberRTCStats)
        val publisher = report(room::getPublisherRTCStats)
        if (BuildConfig.DEBUG && samples++ % 4 == 0) figures(subscriber, publisher)
        return (subscriber + publisher).sumOf { s -> if (s.type == "transport" || s.type == "inbound-rtp") bytes(s) else 0L }
    }

    /**
     * Debug builds only: what the call carried so far, every two seconds
     * (one line of the log tag HearthCall), for the live check
     * (LiveTalkMatrix reads it): the others' sound and pictures received
     * and this phone's sent, in bytes; the picture's size and frames a
     * second as decoded; the remote sources subscribed; and how the media
     * travels (the selected candidate: host, srflx or relay).
     */
    private fun figures(subscriber: Collection<livekit.org.webrtc.RTCStats>, publisher: Collection<livekit.org.webrtc.RTCStats>) {
        fun num(s: livekit.org.webrtc.RTCStats, k: String) = (s.members[k] as? Number)?.toLong() ?: 0L
        fun sum(from: Collection<livekit.org.webrtc.RTCStats>, type: String, kind: String, k: String) =
            from.filter { it.type == type && it.members["kind"] == kind }.sumOf { num(it, k) }
        val video = subscriber.filter { it.type == "inbound-rtp" && it.members["kind"] == "video" }.maxByOrNull { num(it, "frameWidth") }
        val pair = subscriber.firstOrNull { it.type == "candidate-pair" && it.members["nominated"] == true && it.members["state"] == "succeeded" }
        val local = pair?.let { p -> subscriber.firstOrNull { it.id == p.members["localCandidateId"] } }
        val sources = room.remoteParticipants.values.flatMap { p -> p.trackPublications.values.filter { it.subscribed }.map { it.source.name.lowercase() } }
        android.util.Log.d(
            "HearthCall",
            "fig ain=${sum(subscriber, "inbound-rtp", "audio", "bytesReceived")} aout=${sum(publisher, "outbound-rtp", "audio", "bytesSent")}" +
                " vin=${sum(subscriber, "inbound-rtp", "video", "bytesReceived")} vout=${sum(publisher, "outbound-rtp", "video", "bytesSent")}" +
                " w=${video?.let { num(it, "frameWidth") } ?: 0} h=${video?.let { num(it, "frameHeight") } ?: 0}" +
                " fps=${(video?.members?.get("framesPerSecond") as? Number)?.toDouble() ?: 0.0}" +
                " src=${sources.sorted().joinToString(",").ifEmpty { "-" }} path=${local?.members?.get("candidateType") ?: "-"}/${local?.members?.get("protocol") ?: "-"}",
        )
    }

    /**
     * The room's end-to-end encryption, kept from joining: LiveKit (2.29)
     * forgets it before it takes the others' tracks away as a room closes,
     * so their frame decryptors were never let go, and one reporting a
     * state afterwards read its track gone and took the app down (an
     * abort in WebRTC's signalling thread on hanging up, the live call
     * check of 2026-12-13). Each one is let go here as its track goes,
     * and all of them before this phone leaves a room.
     */
    private var e2ee: io.livekit.android.e2ee.E2EEManager? = null

    private fun dropCryptor(track: Track, publication: io.livekit.android.room.track.TrackPublication, participant: io.livekit.android.room.participant.RemoteParticipant) {
        runCatching { e2ee?.removeSubscribedTrack(track, publication, participant, room) }
    }

    private fun dropCryptors() {
        val e = e2ee ?: return
        for (p in room.remoteParticipants.values) {
            for (pub in p.trackPublications.values) pub.track?.let { dropCryptor(it, pub, p) }
        }
        val me = room.localParticipant
        for (pub in me.trackPublications.values) pub.track?.let { t -> runCatching { e.removePublishedTrack(t, pub, me, room) } }
    }

    /** The samples taken, for the debug builds' figures. */
    private var samples = 0

    override var onCameraFailed: () -> Unit = {}

    /** The camera on or off, and whether it is on then. One that cannot
     *  start never fails the call: before, a video call failed at once
     *  where another app held the camera; now the call goes on with the
     *  camera shown off. One that did not turn off is on, by LiveKit's own
     *  word. A later choice made meanwhile stands. */
    private suspend fun camera(on: Boolean): Boolean {
        val done = runCatching { room.localParticipant.setCameraEnabled(on) }.getOrDefault(false)
        currentCoroutineContext().ensureActive()
        if (!ready || cameraOn != on) return cameraOn
        cameraOn = if (done) on else room.localParticipant.isCameraEnabled
        showLocal(cameraOn)
        return cameraOn
    }

    private fun showLocal(on: Boolean) {
        local.value = if (on) room.localParticipant.getTrackPublication(Track.Source.CAMERA)?.track as? LocalVideoTrack else null
    }

    private suspend fun microphone(on: Boolean): Boolean {
        val done = runCatching { room.localParticipant.setMicrophoneEnabled(on) }.getOrDefault(false)
        currentCoroutineContext().ensureActive()
        // LiveKit's own word when the change failed: not turned off, it is on.
        return if (done) on else room.localParticipant.isMicrophoneEnabled
    }

    override suspend fun setMicrophone(on: Boolean): Boolean {
        microphoneOn = on
        if (!ready || held) return on
        return microphone(on).also { if (microphoneOn == on) microphoneOn = it }
    }

    override suspend fun setCamera(on: Boolean): Boolean {
        cameraOn = on
        if (!ready || held) return on
        return camera(on)
    }

    override fun setHeld(held: Boolean) {
        if (this.held == held) return
        this.held = held
        room.setSpeakerMute(held)
        if (!ready) return
        scope.launch {
            if (microphoneOn) runCatching { room.localParticipant.setMicrophoneEnabled(!held) }
            if (cameraOn) {
                val done = runCatching { room.localParticipant.setCameraEnabled(!held) }.getOrDefault(false)
                showLocal(!held && done)
            }
        }
    }

    override suspend fun shareScreen(consent: ScreenConsent): Boolean = ready && !held && screen.start(consent)

    override fun stopSharing() = screen.stop()

    override fun flipCamera() {
        val track = local.value ?: return
        val front = track.options.position != CameraPosition.BACK
        track.switchCamera(position = if (front) CameraPosition.BACK else CameraPosition.FRONT)
    }

    override fun rekey(key: ByteArray, index: Int) {
        keys.rtcKeyProvider.setSharedKey(index, key)
    }

    override suspend fun leave() {
        leaving = true
        ready = false
        screen.stop()
        dropCryptors()
        room.disconnect()
        // The room is let go only once LiveKit has closed it: released at
        // once, its frame decryptor's thread still took the other side's
        // frames and the app died in WebRTC (SIGSEGV in FrameCryptorTransformer
        // on hanging up, the live call check of 2026-12-13).
        withTimeoutOrNull(3_000) {
            while (room.state != Room.State.DISCONNECTED) kotlinx.coroutines.delay(50)
        }
        kotlinx.coroutines.delay(300)
        remote.value = null
        local.value = null
        cameras.value = emptyMap()
        others.value = emptyList()
        hasRemote.value = false
        e2ee = null
        room.release()
        scope.cancel()
    }

    @Composable
    override fun Remote(modifier: Modifier) {
        val track by remote.collectAsState()
        val screen by remoteIsScreen.collectAsState()
        val said = androidx.compose.ui.res.stringResource(if (screen) com.danvics.hearth.talk.R.string.shared_screen else com.danvics.hearth.talk.R.string.camera)
        track?.let {
            Renderer(it, modifier.testTag("call-remote").semantics { contentDescription = said })
        }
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
        // All of it made again for another track: AndroidView keeps the view
        // it was first given, so a shared screen after a camera would stay
        // behind the camera's last picture and its video never be asked for.
        androidx.compose.runtime.key(track) {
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
}
