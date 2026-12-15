package com.danvics.hearth.copilot

import android.media.AudioAttributes
import android.media.MediaPlayer
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.danvics.hearth.core.CopilotInterface
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.copilotSpeechPieces
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.async
import kotlinx.coroutines.launch

/**
 * Read aloud under an answer (the web's aloud.tsx): the core cuts the
 * answer into the pieces said (no code, no citation numbers; sentence
 * ends), Hearth speaks each in the person's chosen voice (Settings >
 * Copilot's Voice, or their Reader voice) as an audio file, and
 * [MediaPlayer] plays it; the next piece is fetched while one plays, so
 * the reading runs on without gaps. Pressed again, or another answer
 * read, it stops.
 */
class CopilotAloud(
    private val core: CopilotInterface,
    private val scope: CoroutineScope,
    private val failed: (String) -> Unit,
) {
    /** The answer being read (its item's id), or null. */
    var reading by mutableStateOf<String?>(null)
        private set

    private var pieces: List<String> = emptyList()
    private var next = 0
    private val fetched = mutableMapOf<Int, Deferred<String?>>()
    private var player: MediaPlayer? = null

    /** The reading's own number: a newer reading or a stop ends the older. */
    private var round = 0

    /** Reads answer [id] (its Markdown [text]), or stops it when it is the
     *  one being read. */
    fun toggle(id: String, text: String) {
        if (reading == id) {
            stop()
            return
        }
        stop()
        pieces = copilotSpeechPieces(text)
        if (pieces.isEmpty()) return
        reading = id
        round++
        next = 0
        playNext()
    }

    /** Stops reading. */
    fun stop() {
        round++
        player?.release()
        player = null
        fetched.values.forEach { it.cancel() }
        fetched.clear()
        reading = null
    }

    /** The piece at [i]'s file, fetched once. */
    private fun fetch(i: Int): Deferred<String?>? {
        if (i >= pieces.size) return null
        return fetched.getOrPut(i) {
            val text = pieces[i]
            scope.async {
                try {
                    core.speech(text)
                } catch (e: CoreException) {
                    null
                }
            }
        }
    }

    private fun playNext() {
        if (reading == null) return
        val me = round
        val i = next++
        val piece = fetch(i) ?: return stop()
        scope.launch {
            val file = piece.await()
            if (round != me) return@launch
            if (file == null) {
                stop()
                failed("Read aloud failed")
                return@launch
            }
            fetch(i + 1)
            try {
                player?.release()
                player = MediaPlayer().apply {
                    setAudioAttributes(
                        AudioAttributes.Builder()
                            .setUsage(AudioAttributes.USAGE_MEDIA)
                            .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
                            .build(),
                    )
                    setDataSource(file)
                    setOnCompletionListener { if (round == me) playNext() }
                    prepare()
                    start()
                }
            } catch (e: java.io.IOException) {
                stop()
                failed("Read aloud failed")
            } catch (e: IllegalStateException) {
                stop()
                failed("Read aloud failed")
            }
        }
    }
}
