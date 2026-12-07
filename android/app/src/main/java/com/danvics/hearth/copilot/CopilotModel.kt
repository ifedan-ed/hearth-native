package com.danvics.hearth.copilot

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.danvics.hearth.app.words
import com.danvics.hearth.core.CopilotAttachment
import com.danvics.hearth.core.CopilotChat
import com.danvics.hearth.core.CopilotInterface
import com.danvics.hearth.core.CopilotPrefs
import com.danvics.hearth.core.CopilotRunInterface
import com.danvics.hearth.core.CopilotSteps
import com.danvics.hearth.core.CopilotThread
import com.danvics.hearth.core.CopilotTurn
import com.danvics.hearth.core.CopilotUpdate
import com.danvics.hearth.core.CoreException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.launch

/**
 * The Copilot's state for the session: the chats (from the device at
 * once, Hearth's list behind), the chat open with its turns, the turn
 * being written as it streams, what the next question carries (the
 * model, files attached) and the person's Show steps.
 *
 * A turn streams through the core ([CopilotRunInterface.next]): each
 * call hands over everything that arrived since the last, so the turn
 * is drawn once per update and never falls behind a fast model. When it
 * ends, the chat as Hearth keeps it replaces the streamed turn.
 *
 * While a chat is open, turns made on the person's other devices are
 * heard of on Hearth's live event stream (the core's watch) and the chat
 * is read again, so the next question is asked after them.
 *
 * [onTaken] is told when an update has been taken (the screen's span
 * for "streamed text drawn within a frame" ends at its next frame).
 */
class CopilotModel(
    private val core: CopilotInterface,
    private val onTaken: () -> Unit = {},
) : ViewModel() {
    /** The chats, pinned first, then newest. */
    var chats by mutableStateOf<List<CopilotChat>>(emptyList())
        private set

    /** The person's settings and the models offered. */
    var prefs by mutableStateOf(ended(NO_PREFS) { core.prefs() })
        private set

    /** The chat open: its id (0: a new chat, not sent yet), null: none. */
    var chat by mutableStateOf<Long?>(null)
        private set

    /** Its title. */
    var title by mutableStateOf("")
        private set

    /** Its turns, oldest first; the one being written is the last. */
    var turns by mutableStateOf<List<CopilotTurn>>(emptyList())
        private set

    /** Older turns are on Hearth. */
    var more by mutableStateOf(false)
        private set

    /** An answer is being written from this device. */
    var writing by mutableStateOf(false)
        private set

    /** The model the next question goes to (empty: the person's). */
    var model by mutableStateOf("")

    /** Files attached to the next question. */
    var attached by mutableStateOf<List<CopilotAttachment>>(emptyList())
        private set

    /** The turn whose Summary is open (its key), or null. */
    var summary by mutableStateOf<Long?>(null)

    /** Hearth could not be reached at the last refresh. */
    var offline by mutableStateOf(false)
        private set

    private val problems = MutableSharedFlow<String>(extraBufferCapacity = 4)

    /** Refusals and failures, for the snackbar. */
    val problem: SharedFlow<String> = problems.asSharedFlow()

    /** The words of a question Hearth refused, given back to the field. */
    var returned by mutableStateOf<String?>(null)

    /** The turn followed: another start, chat or new chat moves it on,
     *  and an older turn's updates are no longer taken here. */
    private var following = 0

    /** The watch for turns made elsewhere, while a chat is open. */
    private var watching: Job? = null

    init {
        reload()
        refresh()
    }

    /** The model answering when none is chosen. */
    val effectiveModel: String get() = model.ifEmpty { prefs.mine }

    /** Reads the chats from the device. */
    fun reload() {
        chats = ended(emptyList()) { core.chats(LISTED.toUInt(), 0u) }
    }

    /** Hearth's chats and settings brought to the device. */
    fun refresh() {
        viewModelScope.launch {
            try {
                if (core.refreshChats()) reload()
                prefs = core.refreshPrefs()
                offline = false
            } catch (e: CoreException.Offline) {
                offline = true
            } catch (e: CoreException) {
                say(e)
            }
        }
    }

    /** Opens chat [id]: its turns from the device at once, Hearth's behind. */
    fun open(id: Long) {
        if (chat == id) return
        watch()
        following++
        writing = false
        chat = id
        summary = null
        attached = emptyList()
        val kept = ended(null) { core.thread(id) }
        title = kept?.title ?: chats.firstOrNull { it.id == id }?.title.orEmpty()
        show(kept)
        viewModelScope.launch {
            try {
                if (chat == id && !writing) show(core.refreshThread(id))
            } catch (e: CoreException.Offline) {
                offline = true
            } catch (e: CoreException) {
                say(e)
            }
        }
    }

    /** A new chat, empty until its first question. */
    fun newChat() {
        following++
        writing = false
        chat = 0
        title = ""
        turns = emptyList()
        more = false
        summary = null
        attached = emptyList()
    }

    /** Back to the list (phones). */
    fun close() {
        chat = null
        summary = null
        watching?.cancel()
        watching = null
    }

    /** Follows the live event stream while a chat is open: a turn made on
     *  another device in the chat shown (or events missed while the
     *  stream was down: 0) reads the chat again, unless this device is
     *  writing. */
    private fun watch() {
        if (watching != null) return
        val w = core.watch()
        watching = viewModelScope.launch {
            while (true) {
                try {
                    val changed = w.changed()
                    val id = chat ?: continue
                    if (id == 0L || (changed != 0L && changed != id) || writing) continue
                    val fresh = core.refreshThread(id)
                    if (chat == id && !writing) show(fresh)
                } catch (e: CancellationException) {
                    throw e
                } catch (e: CoreException) {
                    delay(5_000)
                }
            }
        }
    }

    private fun show(t: CopilotThread?) {
        turns = t?.turns.orEmpty()
        more = t?.more ?: false
        if (t != null && t.title.isNotEmpty()) title = t.title
    }

    /** The turns above the first one shown. */
    fun older() {
        val id = chat ?: return
        if (!more || id == 0L) return
        viewModelScope.launch {
            try {
                show(core.older(id))
            } catch (e: CoreException) {
                say(e)
            }
        }
    }

    /** Sends [text] in the chat open (a new chat when none is). The words
     *  come back to the field ([returned]) when Hearth refuses them. */
    fun send(text: String) {
        val q = text.trim()
        if (q.isEmpty() || writing) return
        val id = chat ?: 0L
        if (chat == null) newChat()
        watch()
        val files = attached
        attached = emptyList()
        start {
            try {
                core.send(id, q, model, files.map { it.id })
            } catch (e: CoreException) {
                attached = files
                returned = q
                throw e
            }
        }
    }

    /** Answers turn [key]'s question again. */
    fun again(key: Long) {
        val id = chat ?: return
        start { core.again(id, key, model) }
    }

    /** Goes on with turn [key]'s answer that ended before it finished. */
    fun goOn(key: Long) {
        val id = chat ?: return
        start { core.goOn(id, key) }
    }

    /** Confirms or declines a proposal of turn [key]. */
    fun decide(key: Long, action: Long, yes: Boolean) {
        val id = chat ?: return
        start { core.decide(id, key, action, yes) }
    }

    /** Stops the answer being written; Hearth keeps what was written. */
    fun stop() {
        val id = chat ?: return
        if (id == 0L) return
        viewModelScope.launch {
            try {
                core.stop(id)
            } catch (e: CoreException) {
                say(e)
            }
        }
    }

    /** Starts a turn and follows it to its end. */
    private fun start(open: suspend () -> CopilotRunInterface) {
        if (writing) return
        writing = true
        val me = ++following
        viewModelScope.launch {
            val run = try {
                open()
            } catch (e: CoreException) {
                if (following == me) writing = false
                say(e)
                return@launch
            }
            while (true) {
                val u = run.next() ?: break
                // A chat opened meanwhile: this one goes on in the core
                // (and is kept there), but no longer here.
                if (following != me) return@launch
                take(u)
            }
            if (following == me) writing = false
        }
    }

    /** One update of the turn being written. */
    private fun take(u: CopilotUpdate) {
        if (chat == 0L && u.chat != 0L) {
            chat = u.chat
            reload()
        }
        if (u.title.isNotEmpty()) title = u.title
        val settled = u.thread
        if (u.finished && settled != null) {
            show(settled)
            reload()
        } else {
            turns = turns.take(u.cut.toInt()) + u.turn
        }
        if (u.finished) writing = false
        onTaken()
    }

    /** Attaches a file of Files (its id) to the next question. */
    fun attach(file: Long) {
        viewModelScope.launch {
            try {
                attached = attached + core.attach(file)
            } catch (e: CoreException) {
                say(e)
            }
        }
    }

    /** Takes an attachment off. */
    fun unattach(a: CopilotAttachment) {
        attached = attached - a
        viewModelScope.launch {
            try {
                core.unattach(a.id)
            } catch (e: CoreException) {
                say(e)
            }
        }
    }

    /** Deletes chat [id]. */
    fun delete(id: Long) {
        chats = chats.filter { it.id != id }
        if (chat == id) close()
        viewModelScope.launch {
            try {
                core.delete(id)
            } catch (e: CoreException) {
                say(e)
                reload()
            }
        }
    }

    /** Settings' Show steps. */
    fun setSteps(s: CopilotSteps) {
        prefs = prefs.copy(steps = s)
        viewModelScope.launch {
            try {
                prefs = core.setSteps(s)
            } catch (e: CoreException) {
                say(e)
            }
        }
    }

    /** A page's HTML (the result card's page). */
    suspend fun page(key: String): String? = try {
        core.page(key)
    } catch (e: CoreException) {
        say(e)
        null
    }

    /** A picture's file on the device. */
    suspend fun picture(key: String, dark: Boolean): String? = try {
        core.picture(key, dark)
    } catch (e: CoreException) {
        null
    }

    /** A presentation's, report's or infographic's state. */
    suspend fun made(kind: String, key: String) = try {
        core.made(kind, key)
    } catch (e: CoreException) {
        null
    }

    private fun say(e: CoreException) {
        val w = e.words()
        if (w.isNotEmpty()) problems.tryEmit(w)
    }

    private fun <T> ended(otherwise: T, f: () -> T): T = try {
        f()
    } catch (e: CoreException) {
        otherwise
    }

    companion object {
        /** How many chats the list reads from the device. */
        const val LISTED = 200

        /** Before the device has the settings: off, Summary, no models. */
        val NO_PREFS = CopilotPrefs(available = false, steps = CopilotSteps.SUMMARY, mine = "", models = emptyList())

        /** The span from a stream's update arriving to its frame drawn. */
        const val DRAWN_SPAN = "copilot-stream-drawn"

        /** The span from the Copilot's tap to its chats drawn. */
        const val LIST_SPAN = "copilot-list"
    }
}
