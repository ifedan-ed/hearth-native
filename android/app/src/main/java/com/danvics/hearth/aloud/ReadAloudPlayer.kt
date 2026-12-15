package com.danvics.hearth.aloud

import com.danvics.hearth.core.AloudPieceInfo
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.ReadAloudInterface
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

/** Where read aloud is: the book, the piece being read, whether it is
 *  speaking, and whether the book has ended. */
data class AloudState(
    val fileId: Long,
    val title: String,
    val author: String,
    /** The cover's bytes (for the notification), when there is one. */
    val cover: ByteArray?,
    val piece: AloudPieceInfo?,
    val playing: Boolean,
    val ended: Boolean,
) {
    override fun equals(other: Any?) = other is AloudState && other.fileId == fileId && other.piece == piece &&
        other.playing == playing && other.ended == ended && other.title == title && other.cover === cover

    override fun hashCode() = fileId.hashCode() * 31 + (piece?.start?.toInt() ?: 0)
}

/**
 * Read aloud through one book, as the web's goes: the core's run cuts the
 * chapters into the pieces (sentences, short ones joined, long ones cut),
 * the [engine] speaks each, and the next follows when one is said,
 * chapter after chapter, until the book ends. Play, pause, the piece
 * before or after, and stop; [state] for the reader's highlight and the
 * media session. Everything happens in [scope] (the main thread in the
 * app): the engine's callbacks are brought there.
 */
class ReadAloudPlayer(
    private val core: HearthInterface,
    private val fileId: Long,
    private val title: String,
    private val author: String,
    private val language: String,
    private val engine: SpeechEngine,
    private val scope: CoroutineScope,
) {
    private val run: ReadAloudInterface = core.readerAloud(fileId)
    private val _state = MutableStateFlow(AloudState(fileId, title, author, null, null, playing = false, ended = false))

    /** Where read aloud is. */
    val state: StateFlow<AloudState> = _state.asStateFlow()

    /** Grows with every piece spoken: an engine's word about an older
     *  one (said before a skip) is not acted on. */
    private var spoken = 0L
    private var moving: Job? = null

    /** The cover for the notification. */
    fun cover(bytes: ByteArray?) {
        _state.value = _state.value.copy(cover = bytes)
    }

    /**
     * Starts at the piece holding [offset] in [chapter] (the first words on
     * screen) and speaks on. [onProblem] hears why it could not (offline
     * and the chapter not on the device).
     */
    fun start(chapter: Long, offset: UInt, onProblem: (CoreException) -> Unit = {}) {
        settings()
        move(onProblem) { run.start(chapter, offset) }
    }

    /** The voice and speed as set (Settings > Reader), for the next piece. */
    fun settings() {
        val s = try {
            core.readerSpeech()
        } catch (e: CoreException) {
            return
        }
        engine.configure(language, s.voice, s.speed)
    }

    fun play() {
        val s = _state.value
        if (s.playing) return
        if (s.ended || s.piece == null) return
        _state.value = s.copy(playing = true)
        say(s.piece)
    }

    fun pause() {
        spoken++
        engine.stop()
        _state.value = _state.value.copy(playing = false)
    }

    fun toggle() = if (_state.value.playing) pause() else play()

    /** The next piece (spoken if speaking). */
    fun next() = move { run.next() }

    /** The piece before (spoken if speaking). */
    fun previous() = move(keepEnd = true) { run.previous() }

    /** Stops for good (the run ends with it). */
    fun stop() {
        spoken++
        moving?.cancel()
        engine.stop()
        _state.value = _state.value.copy(playing = false, piece = null, ended = true)
    }

    fun release() {
        stop()
        engine.shutdown()
    }

    /** Goes to the piece [step] answers and speaks it; none: the book ended
     *  (or, with [keepEnd], there was none before: stays where it is). */
    private fun move(onProblem: (CoreException) -> Unit = {}, keepEnd: Boolean = false, step: suspend () -> AloudPieceInfo?) {
        spoken++
        engine.stop()
        moving?.cancel()
        val wasPlaying = _state.value.playing || _state.value.piece == null
        moving = scope.launch {
            val p = try {
                step()
            } catch (e: CoreException) {
                _state.value = _state.value.copy(playing = false)
                onProblem(e)
                return@launch
            }
            if (p == null) {
                if (!keepEnd) _state.value = _state.value.copy(playing = false, ended = true)
                return@launch
            }
            _state.value = _state.value.copy(piece = p, playing = wasPlaying, ended = false)
            if (wasPlaying) say(p)
        }
    }

    private fun say(p: AloudPieceInfo) {
        val mine = ++spoken
        engine.speak(p.text) {
            scope.launch {
                // Said to its end, and still the piece being read: on to the next.
                if (mine == spoken && _state.value.playing) move { run.next() }
            }
        }
    }
}
