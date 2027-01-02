package com.danvics.hearth.talk.meet

import android.Manifest
import android.content.Context
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.viewinterop.AndroidView
import com.danvics.hearth.talk.ui.allowed
import io.livekit.android.AudioOptions
import io.livekit.android.LiveKit
import io.livekit.android.LiveKitOverrides
import io.livekit.android.RoomOptions
import io.livekit.android.events.RoomEvent
import io.livekit.android.events.collect
import io.livekit.android.renderer.TextureViewRenderer
import io.livekit.android.room.Room
import io.livekit.android.room.participant.Participant
import io.livekit.android.room.track.DataPublishReliability
import io.livekit.android.room.track.LocalVideoTrack
import io.livekit.android.room.track.Track
import io.livekit.android.room.track.VideoTrack
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject
import java.util.UUID

/**
 * A meeting's call over LiveKit: no frame encryption (a meeting has no
 * end-to-end key), LiveKit's own audio handling (no system call service:
 * a meeting is joined from its link, never rung), and the chat on the
 * data channel in the web's format (web/src/screens/talk/call/chat.ts):
 * `{"t":"m","id","text"}` to everyone, and `{"t":"h","msgs":[...]}`, the
 * chat so far, from the one in the call longest to a newcomer alone. A
 * history is taken only from someone who was there before this device.
 */
class LiveKitMeeting(context: Context) : MeetingMedia {
    private val app = context.applicationContext
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    private val room: Room = run {
        LiveKit.init(app)
        LiveKit.create(
            app, RoomOptions(adaptiveStream = true, dynacast = true),
            // As in a call (LiveKitEngine): no microphone ahead of its track.
            LiveKitOverrides(audioOptions = AudioOptions(disableAudioPrewarming = true)),
        )
    }
    private val remote = MutableStateFlow<VideoTrack?>(null)
    private val local = MutableStateFlow<LocalVideoTrack?>(null)
    private val lines = MutableStateFlow<List<ChatLine>>(emptyList())
    private val notSeen = MutableStateFlow(0)
    private val names = MutableStateFlow<List<String>>(emptyList())
    override val chat: StateFlow<List<ChatLine>> = lines.asStateFlow()
    override val unread: StateFlow<Int> = notSeen.asStateFlow()
    override val people: StateFlow<List<String>> = names.asStateFlow()
    private val gone = MutableSharedFlow<Unit>(extraBufferCapacity = 1)
    override val lost: SharedFlow<Unit> = gone
    /** Joined and not left: only then is a disconnect a loss. */
    private var joined = false
    /** The room's events are read once, also when it is joined again. */
    private var listening = false
    private var open = false
    /** Who was in the call before this device came: a history is taken
     *  from them only, and a newcomer gets ours only when none of them is
     *  left to give it. */
    private val earlier = HashSet<String>()

    override suspend fun connect(url: String, token: String, video: Boolean): MeetingDevices {
        if (!listening) listen()
        earlier.clear()
        room.connect(url, token)
        joined = true
        room.remoteParticipants.values.mapNotNullTo(earlier) { it.identity?.value }
        seen()
        // Without the person's permission the meeting goes on muted; the
        // microphone's button turns it on once allowed (a track published
        // before that would stay silent).
        val on = MeetingDevices(
            microphone = allowed(app, Manifest.permission.RECORD_AUDIO) && setMicrophone(true),
            camera = video && setCamera(true),
        )
        findRemote()
        return on
    }

    private fun listen() {
        listening = true
        scope.launch {
            room.events.collect { e ->
                when (e) {
                    is RoomEvent.DataReceived -> if (e.topic == TOPIC) e.participant?.let { received(e.data, it) }
                    is RoomEvent.ParticipantConnected -> {
                        seen()
                        if (keeper()) handOver(e.participant)
                    }
                    is RoomEvent.ParticipantDisconnected -> {
                        earlier.remove(e.participant.identity?.value)
                        seen()
                        findRemote()
                    }
                    is RoomEvent.TrackSubscribed, is RoomEvent.TrackUnsubscribed -> findRemote()
                    // LiveKit mends a broken connection itself: this is the
                    // room closed, or the connection given up.
                    is RoomEvent.Disconnected -> if (joined) {
                        joined = false
                        local.value = null
                        remote.value = null
                        gone.tryEmit(Unit)
                    }
                    else -> Unit
                }
            }
        }
    }

    private fun seen() {
        names.value = room.remoteParticipants.values.map { it.name?.takeIf(String::isNotEmpty) ?: it.identity?.value.orEmpty() }
    }

    /** This device came before every other one still here but the newcomer. */
    private fun keeper(): Boolean = earlier.none { id -> room.remoteParticipants.values.any { it.identity?.value == id } }

    private fun handOver(to: Participant) {
        val held = lines.value
        val id = to.identity ?: return
        if (held.isEmpty()) return
        val msgs = JSONArray()
        for (l in held) {
            msgs.put(JSONObject().put("id", l.id).put("from", l.from).put("name", l.name).put("text", l.text).put("at", l.atMs))
        }
        val packet = JSONObject().put("t", "h").put("msgs", msgs).toString().toByteArray()
        scope.launch { runCatching { room.localParticipant.publishData(packet, DataPublishReliability.RELIABLE, TOPIC, listOf(id)) } }
    }

    private fun received(data: ByteArray, from: Participant) {
        val m = runCatching { JSONObject(String(data)) }.getOrNull() ?: return
        val who = from.identity?.value.orEmpty()
        when (m.optString("t")) {
            "m" -> {
                val text = m.optString("text").take(MAX_TEXT)
                val id = m.optString("id")
                if (id.isEmpty() || text.isEmpty()) return
                keep(listOf(ChatLine(id, who, from.name?.takeIf(String::isNotEmpty) ?: who, text, System.currentTimeMillis(), false)), fresh = true)
            }
            "h" -> {
                if (who !in earlier) return
                val me = room.localParticipant.identity?.value
                val msgs = m.optJSONArray("msgs") ?: return
                val got = (0 until msgs.length()).mapNotNull { i ->
                    val x = msgs.optJSONObject(i) ?: return@mapNotNull null
                    val id = x.optString("id")
                    if (id.isEmpty() || !x.has("text")) return@mapNotNull null
                    ChatLine(id, x.optString("from"), x.optString("name"), x.optString("text").take(MAX_TEXT), x.optLong("at"), x.optString("from") == me)
                }
                keep(got, fresh = false)
            }
        }
    }

    /** Adds lines not held yet, in time order; new ones count as unread
     *  while the chat is closed. */
    private fun keep(add: List<ChatLine>, fresh: Boolean) {
        val have = lines.value.mapTo(HashSet()) { it.id }
        val news = add.filter { it.id !in have }
        if (news.isEmpty()) return
        lines.value = (lines.value + news).sortedBy { it.atMs }.takeLast(KEEP)
        if (fresh && !open) notSeen.value += news.count { !it.mine }
    }

    override suspend fun say(text: String): Boolean {
        val t = text.trim().take(MAX_TEXT)
        if (t.isEmpty()) return false
        val id = UUID.randomUUID().toString()
        val packet = JSONObject().put("t", "m").put("id", id).put("text", t).toString().toByteArray()
        // publishData answers a Result of its own: a refusal is not thrown.
        val sent = runCatching { room.localParticipant.publishData(packet, DataPublishReliability.RELIABLE, TOPIC).getOrThrow() }.isSuccess
        if (!sent) return false
        val me = room.localParticipant
        keep(listOf(ChatLine(id, me.identity?.value.orEmpty(), me.name.orEmpty(), t, System.currentTimeMillis(), true)), fresh = true)
        return true
    }

    override fun chatSeen(open: Boolean) {
        this.open = open
        if (open) notSeen.value = 0
    }

    private fun findRemote() {
        val track = room.remoteParticipants.values.firstNotNullOfOrNull { p ->
            p.videoTrackPublications.firstOrNull { (pub, _) -> pub.source == Track.Source.CAMERA }?.second as? VideoTrack
        }
        remote.value = track
    }

    /** LiveKit's own word when the change failed: a microphone that did not
     *  turn off is on. */
    override suspend fun setMicrophone(on: Boolean): Boolean =
        if (runCatching { room.localParticipant.setMicrophoneEnabled(on) }.getOrDefault(false)) on else room.localParticipant.isMicrophoneEnabled

    override suspend fun setCamera(on: Boolean): Boolean {
        // As the microphone: one that did not turn off is on.
        val now = if (runCatching { room.localParticipant.setCameraEnabled(on) }.getOrDefault(false)) on else room.localParticipant.isCameraEnabled
        local.value = if (now) room.localParticipant.getTrackPublication(Track.Source.CAMERA)?.track as? LocalVideoTrack else null
        return now
    }

    override suspend fun leave() {
        joined = false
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
    override fun Self(modifier: Modifier) {
        val track by local.collectAsState()
        track?.let { Renderer(it, modifier) }
    }

    @Composable
    private fun Renderer(track: VideoTrack, modifier: Modifier) {
        // All of it made again for another track: AndroidView keeps the view
        // it was first given, so a shared screen after a camera would stay
        // behind the camera's last picture and its video never be asked for.
        androidx.compose.runtime.key(track) {
            val view = remember(track) { TextureViewRenderer(app).also { room.initVideoRenderer(it) } }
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

    private companion object {
        /** The web's chat topic and bounds (chat.ts). */
        const val TOPIC = "hearth.chat"
        const val MAX_TEXT = 2000
        const val KEEP = 300
    }
}
