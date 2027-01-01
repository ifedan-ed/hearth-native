package com.danvics.hearth.talk.call

import com.danvics.hearth.core.BoardPoint
import com.danvics.hearth.core.BoardScene
import com.danvics.hearth.core.BoardShape
import com.danvics.hearth.core.CallBoard
import com.danvics.hearth.core.boardAsk
import com.danvics.hearth.core.boardAsked
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** What a finger does on the board. [kind] is the core's name of what it draws. */
enum class BoardTool(val kind: String? = null) {
    Pen("freedraw"), Rectangle("rectangle"), Ellipse("ellipse"), Diamond("diamond"), Line("line"), Arrow("arrow"), Text, Eraser;

    companion object {
        /** Those behind the one shapes button. */
        val shapes = listOf(Rectangle, Ellipse, Diamond, Line, Arrow)
    }
}

/** How the last Save went. */
enum class BoardSaved { ToChat, Again, Failed }

data class BoardUi(
    /** The drawing, once someone opened or drew on it. */
    val scene: BoardScene? = null,
    /** What the finger is drawing now. */
    val drawing: BoardShape? = null,
    /** It is on this screen: from when someone opens it, until the person
     *  goes back to the call, whoever opened it last does (it closes for
     *  everyone), or someone else starts to share a screen. */
    val open: Boolean = false,
    val tool: BoardTool = BoardTool.Pen,
    val colour: String = BoardModel.COLOURS[0],
    /** Where words being written go. */
    val writing: BoardPoint? = null,
    val saving: Boolean = false,
    val saved: BoardSaved? = null,
)

/**
 * The whiteboard of the room this phone is in: the drawing as the core
 * keeps it ([CallBoard]: the web's elements, its merging and erasing), what
 * the person's finger does to it, and the packets both ways.
 */
class BoardModel(
    private val scope: CoroutineScope,
    /** Sends a packet to the room, or to one in it. */
    private val send: suspend (ByteArray, String?) -> Unit,
    /** Whether this phone hands the board to someone who asks. */
    private val keeps: (String) -> Boolean,
    private val keep: suspend (CallBoard, picture: String, saved: String?) -> String?,
) {
    private val state = MutableStateFlow(BoardUi())
    val ui: StateFlow<BoardUi> = state.asStateFlow()
    private var core = CallBoard()
    private var sending: Job? = null
    /** Where the board was saved, for the next Save to go over it. */
    private var place: String? = null
    /** Where the finger was last. */
    private var last: BoardPoint? = null
    private var moved = false

    /** In a room: its board so far is asked of whoever keeps it. Another
     *  room than before ([anew]) has a board of its own. */
    suspend fun enter(anew: Boolean) {
        if (anew) {
            sending?.cancel()
            sending = null
            core = CallBoard()
            place = null
            last = null
            state.update { BoardUi(tool = it.tool, colour = it.colour) }
        }
        send(boardAsk(), null)
    }

    /** A packet from someone in the room. */
    fun received(data: ByteArray, from: String?) {
        if (boardAsked(data)) {
            if (from != null && keeps(from)) scope.launch { core.handover().forEach { send(it, from) } }
        } else if (core.take(data)) {
            show()
        }
    }

    /** The board as it is now: opened for everyone it comes up here too,
     *  closed for everyone it goes. */
    private fun show() {
        val before = state.value.scene?.shown == true
        val scene = core.scene()
        state.update { it.copy(scene = scene, open = it.open || (scene.shown && !before)) }
        if (before && !scene.shown) hide()
    }

    /** The person opens the board: for everyone, when nobody had. */
    fun open() {
        core.open()?.let { scope.launch { send(it, null) } }
        show()
        state.update { it.copy(open = true) }
    }

    /** Back to the call: for everyone when this phone opened the board last,
     *  else the board goes on without this screen. */
    fun close() {
        hide()
        core.closeForAll()?.let { packet ->
            state.update { it.copy(scene = core.scene()) }
            scope.launch { send(packet, null) }
        }
    }

    /** Off this screen alone, nobody told; its button brings it back. */
    fun hide() {
        up()
        state.update { it.copy(open = false, writing = null) }
    }

    fun choose(tool: BoardTool) = state.update { it.copy(tool = tool) }

    fun choose(colour: String) = state.update { it.copy(colour = colour) }

    fun down(at: BoardPoint) {
        val s = state.value
        last = at
        moved = false
        s.tool.kind?.let { core.begin(it, s.colour, at) }
    }

    /** The finger moved through these points; [reach] is half the eraser. */
    fun move(through: List<BoardPoint>, reach: Double) {
        val from = last ?: return
        last = through.lastOrNull() ?: return
        moved = true
        when (state.value.tool) {
            BoardTool.Text -> Unit
            BoardTool.Eraser -> {
                var at = from
                var gone = false
                for (p in through) {
                    gone = core.erase(at, p, reach) || gone
                    at = p
                }
                if (gone) changed()
            }
            else -> {
                val drawn = core.extend(through)
                state.update { it.copy(drawing = drawn) }
                flush()
            }
        }
    }

    fun up(reach: Double = 0.0) {
        val at = last ?: return
        last = null
        when (state.value.tool) {
            BoardTool.Text -> if (!moved) state.update { it.copy(writing = at) }
            BoardTool.Eraser -> if (!moved && core.erase(at, at, reach)) changed()
            else -> {
                core.finish()
                changed()
            }
        }
    }

    /** A second finger came down: what the first began was no drawing. */
    fun cancel() {
        last = null
        core.cancel()
        changed()
    }

    /** The words written where the person touched; none puts nothing there. */
    fun write(words: String) {
        val s = state.value
        state.update { it.copy(writing = null) }
        if (s.writing != null && core.write(words, s.colour, s.writing)) changed()
    }

    /** Keeps the board in the chat; [picture] draws it into a PNG file. */
    fun save(picture: suspend (BoardScene) -> String) {
        if (state.value.saving) return
        val scene = core.scene()
        val board = core
        state.update { it.copy(saving = true, saved = null) }
        scope.launch {
            val before = place
            val saved = try {
                val now = keep(board, picture(scene), before)
                if (board === core) place = now
                if (before == null) BoardSaved.ToChat else BoardSaved.Again
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                BoardSaved.Failed
            }
            state.update { it.copy(saving = false, saved = saved) }
            delay(SAID_MS)
            state.update { it.copy(saved = null) }
        }
    }

    private fun changed() {
        state.update { it.copy(scene = core.scene(), drawing = null) }
        flush()
    }

    /** What changed goes to the room, at most every [SEND_EVERY_MS]: a
     *  stroke shows on the others' screens as it is drawn. One sender, so
     *  the packets go in order. */
    private fun flush() {
        if (sending?.isActive == true) return
        sending = scope.launch {
            while (true) {
                delay(SEND_EVERY_MS)
                val packets = core.outgoing()
                if (packets.isEmpty()) break
                packets.forEach { send(it, null) }
            }
        }
    }

    companion object {
        /** The web's (Board.tsx). */
        const val SEND_EVERY_MS = 60L
        private const val SAID_MS = 3_000L
        /** The web's own five for a line: black, red, green, blue, orange. */
        val COLOURS = listOf("#1e1e1e", "#e03131", "#2f9e44", "#1971c2", "#f08c00")
    }
}
