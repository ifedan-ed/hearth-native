package com.danvics.hearth.talk.platform

import android.content.Context
import android.media.MediaPlayer
import android.media.MediaRecorder
import android.os.SystemClock
import java.io.File
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

/** A recorded voice note: the file (AAC in MP4), its length and 48 bars. */
class VoiceNote(val file: File, val durationMs: Long, val waveform: List<Int>)

/**
 * Voice notes as the web records them: AAC in an MP4 file (audio/mp4),
 * mono, 64 kb/s. While recording, the microphone's level is read ten
 * times a second; the levels make the waveform (48 bars, 0 to 255) that
 * travels with the note, as the web's do.
 */
class VoiceRecorder(private val context: Context) {
    private var recorder: MediaRecorder? = null
    private var file: File? = null
    private var started = 0L
    private val levels = ArrayList<Int>()
    private var sampling: Job? = null
    private val level = MutableStateFlow(0)

    /** The microphone's level now (0 to 255), for the recording's mark. */
    val current: StateFlow<Int> = level.asStateFlow()
    private val recentLevels = MutableStateFlow<List<Int>>(emptyList())
    /** The latest levels (0 to 255), for the locked panel's live waveform. */
    val recent: StateFlow<List<Int>> = recentLevels.asStateFlow()
    private val pausedFlow = MutableStateFlow(false)
    /** Paused (the locked panel's pause): the clock and the levels stand. */
    val paused: StateFlow<Boolean> = pausedFlow.asStateFlow()
    /** Time spent paused, and when the pause began (0: not paused). */
    private var pausedMs = 0L
    private var pausedAt = 0L

    /** The length recorded so far, pauses left out. */
    fun elapsedMs(): Long {
        if (recorder == null) return 0
        val now = SystemClock.elapsedRealtime()
        return now - started - pausedMs - (if (pausedAt > 0) now - pausedAt else 0)
    }

    /** Pauses or goes on (a locked recording). */
    fun togglePause() {
        val r = recorder ?: return
        if (pausedFlow.value) {
            r.resume()
            pausedMs += SystemClock.elapsedRealtime() - pausedAt
            pausedAt = 0
        } else {
            r.pause()
            pausedAt = SystemClock.elapsedRealtime()
        }
        pausedFlow.value = !pausedFlow.value
    }

    /** Starts recording (the microphone permission is granted). */
    fun start(scope: CoroutineScope) {
        val out = File(context.cacheDir, "voice/${System.currentTimeMillis()}.m4a").also { it.parentFile?.mkdirs() }
        @Suppress("DEPRECATION")
        val made = if (android.os.Build.VERSION.SDK_INT >= 31) MediaRecorder(context) else MediaRecorder()
        val r = made.apply {
            setAudioSource(MediaRecorder.AudioSource.VOICE_RECOGNITION)
            setOutputFormat(MediaRecorder.OutputFormat.MPEG_4)
            setAudioEncoder(MediaRecorder.AudioEncoder.AAC)
            setAudioChannels(1)
            setAudioSamplingRate(44_100)
            setAudioEncodingBitRate(64_000)
            setOutputFile(out.path)
            prepare()
            start()
        }
        recorder = r
        file = out
        started = SystemClock.elapsedRealtime()
        pausedMs = 0
        pausedAt = 0
        pausedFlow.value = false
        recentLevels.value = emptyList()
        levels.clear()
        sampling = scope.launch {
            while (isActive) {
                // maxAmplitude is 0..32767 since the last read.
                if (!pausedFlow.value) {
                    val v = (r.maxAmplitude / 128).coerceIn(0, 255)
                    levels += v
                    level.value = v
                    recentLevels.value = (recentLevels.value + v).takeLast(40)
                }
                delay(100)
            }
        }
    }

    /** Stops; the note, or null when it was too short to keep (under half a second). */
    fun stop(): VoiceNote? {
        sampling?.cancel()
        val r = recorder ?: return null
        val f = file ?: return null
        val length = elapsedMs()
        recorder = null
        pausedFlow.value = false
        val ok = runCatching { r.stop() }.isSuccess
        r.release()
        if (!ok || length < 500) {
            f.delete()
            return null
        }
        return VoiceNote(f, length, bars(levels, 48))
    }

    /** Stops and throws the recording away. */
    fun cancel() {
        stop()?.file?.delete()
    }

    companion object {
        /** [levels] resampled to [n] bars (the loudest of each stretch). */
        fun bars(levels: List<Int>, n: Int): List<Int> {
            if (levels.isEmpty()) return List(n) { 0 }
            return List(n) { i ->
                val from = i * levels.size / n
                val to = maxOf(from + 1, (i + 1) * levels.size / n)
                levels.subList(from.coerceAtMost(levels.size - 1), to.coerceAtMost(levels.size)).max()
            }
        }
    }
}

/**
 * Plays one voice note at a time: starting another stops the one playing.
 * [playing] names the message's key and how far it is (0 to 1). A note
 * that plays to its end calls its [toggle]'s onEnd (the chat then plays
 * the next of a run, VoiceRun); a pause or another note does not.
 */
class VoicePlayer {
    private var player: MediaPlayer? = null
    private var ticking: Job? = null
    private val state = MutableStateFlow<Pair<String, Float>?>(null)
    val playing: StateFlow<Pair<String, Float>?> = state.asStateFlow()

    /** Plays [path] as message [key], or pauses it when it is the one
     *  playing; false when it cannot be played. */
    fun toggle(scope: CoroutineScope, key: String, path: String, onEnd: () -> Unit = {}): Boolean {
        if (state.value?.first == key) {
            stop()
            return true
        }
        stop()
        val p = MediaPlayer()
        try {
            p.setDataSource(path)
            p.prepare()
        } catch (e: java.io.IOException) {
            // A note cut off on its way, or in a format this phone lacks.
            p.release()
            return false
        }
        p.setOnCompletionListener { stop(); onEnd() }
        p.start()
        player = p
        state.value = key to 0f
        ticking = scope.launch {
            while (isActive && player === p) {
                state.value = key to (p.currentPosition.toFloat() / p.duration.coerceAtLeast(1))
                delay(50)
            }
        }
        return true
    }

    fun stop() {
        ticking?.cancel()
        player?.let { runCatching { it.stop() }; it.release() }
        player = null
        state.value = null
    }
}

/**
 * Voice notes played one after another, as WhatsApp plays them: when a
 * note ends, the next message below it plays if it is a voice note too
 * (ChatModel.nextVoice: never past a message of another kind, whoever
 * sent it), after a short tone. Each note is marked played as it starts,
 * and the chat keeps the one playing in view. Pausing, or tapping another
 * note, ends the run there (the tapped one starts a run of its own).
 */
class VoiceRun(
    private val player: VoicePlayer,
    private val scope: CoroutineScope,
    private val open: suspend (com.danvics.hearth.talk.model.Message) -> String,
    private val started: (com.danvics.hearth.talk.model.Message) -> Unit,
    private val stopped: () -> Unit,
    private val next: (com.danvics.hearth.talk.model.Message) -> com.danvics.hearth.talk.model.Message?,
) {
    /** A tap on a note's play: it plays (a run follows), or pauses. */
    fun tap(m: com.danvics.hearth.talk.model.Message) {
        if (player.playing.value?.first == m.key) {
            player.stop()
            stopped()
            return
        }
        scope.launch { play(m) }
    }

    private suspend fun play(m: com.danvics.hearth.talk.model.Message) {
        val path = runCatching { open(m) }.getOrNull() ?: return stopped()
        val plays = player.toggle(scope, m.key, path) {
            val following = next(m)
            if (following == null) {
                stopped()
            } else {
                scope.launch {
                    tone()
                    play(following)
                }
            }
        }
        // Marked played only when it does.
        if (plays) started(m) else stopped()
    }

    /** WhatsApp's short tone between two notes of a run. */
    private suspend fun tone() {
        val t = runCatching { android.media.ToneGenerator(android.media.AudioManager.STREAM_MUSIC, 50) }.getOrNull() ?: return
        t.startTone(android.media.ToneGenerator.TONE_PROP_BEEP, 120)
        delay(200)
        t.release()
    }
}
