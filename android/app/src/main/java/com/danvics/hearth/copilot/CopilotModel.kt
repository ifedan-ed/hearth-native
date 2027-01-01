package com.danvics.hearth.copilot

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.danvics.hearth.app.words
import com.danvics.hearth.core.CopilotAttachment
import com.danvics.hearth.core.CopilotChat
import com.danvics.hearth.core.CopilotChatChange
import com.danvics.hearth.core.CopilotFolder
import com.danvics.hearth.core.CopilotFound
import com.danvics.hearth.core.CopilotInterface
import com.danvics.hearth.core.CopilotMade
import com.danvics.hearth.core.CopilotPrefs
import com.danvics.hearth.core.CopilotQuestion
import com.danvics.hearth.core.CopilotRunInterface
import com.danvics.hearth.core.CopilotSaved
import com.danvics.hearth.core.CopilotShared
import com.danvics.hearth.core.CopilotSource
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
import java.io.File

/**
 * The Copilot's state for the session: the chats (from the device at
 * once, Hearth's list behind) with their folders, the chat open with its
 * turns, the turn being written as it streams, what the next question
 * carries (the model, pictures, files attached, where it goes: the end,
 * after an earlier answer, a new version of a question) and the person's
 * Show steps; the history (rename, pin, move, archive, share, delete with
 * Undo, folders and projects, search) and what the Copilot made (cards,
 * saving, downloads), as the web's.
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
    val core: CopilotInterface,
    private val onTaken: () -> Unit = {},
) : ViewModel() {
    /** The chats, pinned first, then newest (one being deleted, while
     *  Undo is offered, left out). */
    var chats by mutableStateOf<List<CopilotChat>>(emptyList())
        private set

    /** The chat folders, in Hearth's order. */
    var folders by mutableStateOf(ended(emptyList()) { core.folders() })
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

    /** Whether the image model may make pictures for the next question
     *  (null: the person's setting). */
    var pictures by mutableStateOf<Boolean?>(null)

    /** Files attached to the next question. */
    var attached by mutableStateOf<List<CopilotAttachment>>(emptyList())
        private set

    /** Files being uploaded to attach, by name. */
    var uploading by mutableStateOf<List<String>>(emptyList())
        private set

    /** Branch from here: the turn (its key) whose answer the next question
     *  follows; null: the chat's end. */
    var branching by mutableStateOf<Long?>(null)
        private set

    /** A question written while an answer is being written, sent when it
     *  ends (the web's queue). */
    var queued by mutableStateOf<String?>(null)
        private set

    /** A new chat's folder (0: none), for New chat in a folder's menu. */
    var folder by mutableStateOf(0L)
        private set

    /** The turn whose Summary is open (its key), or null. */
    var summary by mutableStateOf<Long?>(null)

    /** The turn whose question is being edited in place (its key). */
    var editing by mutableStateOf<Long?>(null)

    /** The list and the selected chat retry separately. A successful
     *  list refresh cannot make an unavailable chat look empty. */
    var historyOffline by mutableStateOf(false)
        private set
    var threadOffline by mutableStateOf(false)
        private set
    val offline: Boolean get() = historyOffline || threadOffline

    /** One ordered stream keeps a retry's dismissal with its own error. */
    internal enum class Read { HISTORY, THREAD }
    internal sealed interface Notice {
        data class Failure(val words: String, val read: Read? = null) : Notice
        data class Settled(val read: Read) : Notice
    }

    private val notices = MutableSharedFlow<Notice>(extraBufferCapacity = 8)
    internal val notice: SharedFlow<Notice> = notices.asSharedFlow()
    private val unsettled = mutableSetOf<Read>()
    private val threadFailure get() = Read.THREAD in unsettled
    private var listRead = 0
    private var refreshing = false
    internal var composer = 0
        private set

    private val told = MutableSharedFlow<Banner>(extraBufferCapacity = 4)

    /** What was just done (Saved, Deleted), with Show or Undo, for the
     *  snackbar. */
    val banner: SharedFlow<Banner> = told.asSharedFlow()

    /** An unsent question waits here if the field is already busy.
     *  Drafts belong to this composer and are never sent automatically. */
    private var drafts by mutableStateOf<List<String>>(emptyList())
    val returned: String? get() = drafts.firstOrNull()

    /** Exchange the draft in the field for the next unsent question. */
    fun recover(current: String): String {
        val next = returned ?: return current
        drafts = if (current.isEmpty()) drafts.drop(1) else drafts.drop(1) + current
        return next
    }

    /** The turn followed: another start, chat or new chat moves it on,
     *  and an older turn's updates are no longer taken here. */
    private var following = 0
    // A successful live update supersedes an earlier manual read without
    // disturbing the answer task's ownership of its queue.
    private var watched = 0

    /** The watch for turns made elsewhere, while a chat is open. */
    private var watching: Job? = null

    /** Chats deleted while Undo is offered: their deletion's job. */
    private val deleting = mutableMapOf<Long, Job>()

    /** Chats being deleted (Undo still offered): no list shows them. */
    var hidden by mutableStateOf<Set<Long>>(emptySet())
        private set

    /** Bumped whenever the device's chats are read again: a list made
     *  from a search (the archive, found chats) is asked for again. */
    var listed by mutableStateOf(0)
        private set

    // (Above init: reload sets them.)
    init {
        reload()
        refresh()
    }

    /** The model answering when none is chosen. */
    val effectiveModel: String get() = model.ifEmpty { prefs.mine }

    /** A picture is attached and the chosen model cannot see pictures (the
     *  composer says so, and does not send). */
    val blind: Boolean
        get() = attached.any { it.kind == "picture" } &&
            prefs.models.firstOrNull { it.name == effectiveModel }?.vision == false

    /** Reads the chats from the device. */
    fun reload() {
        hidden = deleting.keys.toSet()
        chats = ended(chats) { core.chats(LISTED.toUInt(), 0u) }.filter { it.id !in deleting }
        listed++
    }

    /** Hearth's chats, folders and settings brought to the device. */
    fun refresh() {
        val request = ++listRead
        val overlap = refreshing
        refreshing = true
        viewModelScope.launch {
            try {
                if (request != listRead) return@launch
                // An earlier refresh can be the one that updated the local
                // store. A later one may then report nothing changed.
                val changed = core.refreshChats()
                if (request != listRead) return@launch
                if (changed || overlap) reload()
                val settings = core.refreshPrefs()
                if (request != listRead) return@launch
                prefs = settings
                val groups = core.refreshFolders()
                if (request != listRead) return@launch
                folders = groups
                settle(Read.HISTORY)
            } catch (e: CoreException.Offline) {
                if (request == listRead) {
                    settle(Read.HISTORY)
                    historyOffline = true
                }
            } catch (e: CoreException) {
                if (request == listRead) {
                    historyOffline = false
                    if (!threadFailure) say(e, Read.HISTORY)
                }
            } finally {
                if (request == listRead) refreshing = false
            }
        }
    }

    /** Opens chat [id]: its turns from the device at once, Hearth's behind.
     *  The chat already open is left as it is, unless it shows nothing (its
     *  read failed: Hearth restarting, offline): then it is read again, so
     *  a tap on it is never a dead end. */
    fun open(id: Long) {
        if (chat == id && (turns.isNotEmpty() || writing)) return
        watch()
        if (chat != id) {
            settle(Read.THREAD)
            resetComposer()
        }
        writing = false
        chat = id
        val kept = ended(null) { core.thread(id) }
        title = kept?.title ?: chats.firstOrNull { it.id == id }?.title.orEmpty()
        show(kept)
        readThread(id, opening = true) { core.refreshThread(id) }
    }

    /** Retry even a cached chat, without closing its editor. */
    fun retryThread(id: Long) {
        if (chat != id || id == 0L || writing || !threadOffline) return
        readThread(id, opening = true) { core.refreshThread(id) }
    }

    /** Check after the read too. Opening B and then returning to A
     *  makes A's earlier request obsolete even if the id agrees. */
    private fun readThread(id: Long, opening: Boolean = false, read: suspend () -> CopilotThread) {
        val turn = ++following
        val seen = watched
        fun current() = chat == id && following == turn && seen == watched && !writing
        viewModelScope.launch {
            if (!current()) return@launch
            try {
                val thread = read()
                if (!current()) return@launch
                show(thread)
                settle(Read.THREAD)
            } catch (e: CoreException) {
                if (!current()) return@launch
                if (opening && e is CoreException.Offline) {
                    settle(Read.THREAD)
                    threadOffline = true
                } else {
                    if (opening) threadOffline = false
                    say(e, Read.THREAD)
                }
            }
        }
    }

    /** A new chat, empty until its first question (in [folder]: a
     *  project's instructions and files are told from its first question). */
    fun newChat(folder: Long = 0L) {
        settle(Read.THREAD)
        following++
        writing = false
        chat = 0
        title = ""
        turns = emptyList()
        more = false
        resetComposer()
        this.folder = folder
    }

    /** What belongs to the chat left behind. */
    private fun resetComposer() {
        composer++
        drafts = emptyList()
        uploading = emptyList()
        summary = null
        editing = null
        attached = emptyList()
        branching = null
        queued = null
        folder = 0L
    }

    /** Back to the list (phones). */
    fun close() {
        settle(Read.THREAD)
        // A final answer can arrive after archive or delete. Never let
        // its queued question start a new conversation from the list.
        following++
        writing = false
        chat = null
        resetComposer()
        watching?.cancel()
        watching = null
    }

    /** Follows the live event stream while a chat is open: a turn made on
     *  another device in the chat shown (or events missed while the
     *  stream was down: 0) reads the chat again, unless this device is
     *  writing. */
    private fun watch() {
        if (watching != null) return
        // No watch once the account is gone (the app is signing out).
        val w = try {
            core.watch()
        } catch (e: CoreException) {
            return
        }
        watching = viewModelScope.launch {
            while (true) {
                try {
                    val changed = w.changed()
                    val id = chat ?: continue
                    if (id == 0L || (changed != 0L && changed != id) || writing) continue
                    val turn = following
                    val fresh = core.refreshThread(id)
                    if (chat == id && following == turn && !writing) {
                        watched++
                        show(fresh)
                        settle(Read.THREAD)
                    }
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
        if (!more || id == 0L || writing) return
        readThread(id) { core.older(id) }
    }

    /** Both the button and hardware Enter need a complete question
     *  and, while writing, room for it in the queue. */
    fun canSend(text: String): Boolean = text.isNotBlank() && uploading.isEmpty() &&
        !blind && (!writing || queued == null)

    /** Sends [text] in the chat open (a new chat when none is): at the
     *  chat's end, or after the answer Branch from here marked. While an
     *  answer is being written it waits in the queue and goes when that
     *  ends. The words come back to the field ([returned]) when Hearth
     *  refuses them. True only when the field can let the words go. */
    fun send(text: String): Boolean {
        if (!canSend(text)) return false
        val q = text.trim()
        if (writing) {
            queued = q
            return true
        }
        if (chat == null) newChat()
        val id = chat ?: 0L
        watch()
        val files = attached
        attached = emptyList()
        val question = CopilotQuestion(
            text = q, model = model, attachments = files.map { it.id }, pictures = pictures,
            folder = folder, edit = 0L, after = branching ?: 0L,
        )
        branching = null
        start(onRefused = {
            attached = files + attached
            drafts = drafts + q
        }) { core.send(id, question) }
        return true
    }

    /** Takes the queued question back (its words to the field). */
    fun unqueue() {
        val q = queued ?: return
        queued = null
        drafts = drafts + q
    }

    /** Sends [text] as a new version of turn [key]'s question; the earlier
     *  version stays a version away (the arrows under the question). */
    fun edit(key: Long, text: String) {
        val q = text.trim()
        val id = chat ?: return
        if (id == 0L || q.isEmpty() || writing) return
        editing = null
        val question = CopilotQuestion(
            text = q, model = model, attachments = emptyList(), pictures = pictures, folder = 0L, edit = key, after = 0L,
        )
        start { core.send(id, question) }
    }

    /** Edits the last question in place (the Up arrow in an empty field). */
    fun editLast() {
        val t = turns.lastOrNull() ?: return
        if (!writing && t.key > 0) editing = t.key
    }

    /** The next question follows turn [key]'s answer (Branch from here);
     *  null: back to the chat's end. */
    fun branchFrom(key: Long?) {
        branching = key
    }

    /** Answers turn [key]'s question again, with [other] (null: the
     *  composer's model; Answer with another model names one). */
    fun again(key: Long, other: String? = null) {
        val id = chat ?: return
        val m = other ?: model
        start { core.again(id, key, m) }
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

    /** Shows another version of a question ([message]) or another answer
     *  ([run]): Hearth keeps the choice, and the turns below follow it. */
    fun show(message: Long = 0L, run: Long = 0L) {
        val id = chat ?: return
        if (id == 0L || writing || (message == 0L && run == 0L)) return
        readThread(id) { core.show(id, message, run) }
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

    /** Starts a turn and follows it to its end; then the queued question
     *  goes. */
    private fun start(onRefused: () -> Unit = {}, open: suspend () -> CopilotRunInterface) {
        if (writing) return
        writing = true
        val me = ++following
        viewModelScope.launch {
            val run = try {
                open()
            } catch (e: CoreException) {
                if (following != me) return@launch
                writing = false
                if (chat == null) return@launch
                onRefused()
                // The follow-up belongs to the turn that did not start.
                unqueue()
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
            if (following != me) return@launch
            writing = false
            queued?.let { q ->
                queued = null
                // The attachments or model can change while it waits.
                if (!send(q)) drafts = drafts + q
            }
        }
    }

    /** One update of the turn being written. */
    private fun take(u: CopilotUpdate) {
        if (chat == 0L && u.chat != 0L) {
            chat = u.chat
            folder = 0L
            reload()
        }
        if (u.title.isNotEmpty()) title = u.title
        val settled = u.thread
        if (u.finished && settled != null) {
            show(settled)
            settle(Read.THREAD)
            reload()
        } else {
            turns = turns.take(u.cut.toInt()) + u.turn
        }
        if (u.finished) writing = false
        onTaken()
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

    /** The settings and models as the core keeps them (after Settings
     *  changed them). */
    fun reloadPrefs() {
        prefs = ended(prefs) { core.prefs() }
    }

    /** An answer's text with its numbered sources, for Copy. */
    fun copyText(text: String, cited: List<CopilotSource>): String = core.answerCopy(text, cited)

    // The history.

    /** The pinned chats. */
    val pinned: List<CopilotChat> get() = chats.filter { it.pinned }

    /** The chats in no folder that are not pinned. */
    val loose: List<CopilotChat> get() = chats.filter { !it.pinned && it.folder == 0L }

    /** A folder's chats. */
    fun chatsIn(folder: Long): List<CopilotChat> = chats.filter { it.folder == folder }

    private fun changed(c: CopilotChat) {
        if (c.id == chat && c.title.isNotEmpty()) title = c.title
        reload()
    }

    private fun change(id: Long, c: CopilotChatChange, after: () -> Unit = {}) {
        viewModelScope.launch {
            try {
                changed(core.change(id, c))
                after()
            } catch (e: CoreException) {
                say(e)
            }
        }
    }

    /** Renames chat [id]. */
    fun rename(id: Long, to: String) {
        if (to.isNotBlank()) change(id, NO_CHANGE.copy(title = to.trim()))
    }

    /** Pins or unpins chat [id]. */
    fun pin(id: Long, on: Boolean) = change(id, NO_CHANGE.copy(pinned = on))

    /** Moves chat [id] into [folder] (0: out of any folder). */
    fun move(id: Long, folder: Long) = change(id, NO_CHANGE.copy(folder = folder))

    /** Archives chat [id] or brings it back. */
    fun archive(id: Long, on: Boolean, done: () -> Unit = {}) = change(id, NO_CHANGE.copy(archived = on)) {
        if (on && chat == id) close()
        if (!on) {
            viewModelScope.launch {
                try {
                    core.refreshChats()
                } catch (e: CoreException) {
                    say(e)
                }
                reload()
            }
        }
        done()
    }

    /** Shares chat [id] by link; [copy] gets the link. */
    fun share(c: CopilotChat, copy: (String) -> Unit) {
        if (c.share.isNotEmpty()) {
            copy(core.shareLink(c.share))
            return
        }
        viewModelScope.launch {
            try {
                val s = core.share(c.id, true)
                changed(s)
                copy(core.shareLink(s.share))
            } catch (e: CoreException) {
                say(e)
            }
        }
    }

    /** Stops sharing chat [id]. */
    fun stopSharing(id: Long) {
        viewModelScope.launch {
            try {
                changed(core.share(id, false))
            } catch (e: CoreException) {
                say(e)
            }
        }
    }

    /** Deletes chat [id] after a few seconds, Undo offered meanwhile (the
     *  web's); it leaves the list at once. */
    fun delete(id: Long) {
        val name = chats.firstOrNull { it.id == id }?.title.orEmpty()
        if (chat == id) close()
        deleting.remove(id)?.cancel()
        deleting[id] = viewModelScope.launch {
            delay(UNDO_MS)
            deleteNow(id)
        }
        reload()
        told.tryEmit(Banner(name, undo = id))
    }

    /** Takes a deletion back while Undo is offered. */
    fun undoDelete(id: Long) {
        deleting.remove(id)?.cancel()
        reload()
    }

    private suspend fun deleteNow(id: Long) {
        deleting.remove(id)
        try {
            core.delete(id)
        } catch (e: CoreException) {
            say(e)
        }
        reload()
    }

    /** Deletes at once every chat whose Undo is still offered (the app
     *  goes to the background). */
    fun deletePending() {
        val ids = deleting.keys.toList()
        ids.forEach { deleting[it]?.cancel() }
        viewModelScope.launch { ids.forEach { deleteNow(it) } }
    }

    /** The chats whose words hold [words]; in the archive when [archived]. */
    suspend fun search(words: String, archived: Boolean): List<CopilotFound> = try {
        core.search(words, archived)
    } catch (e: CoreException) {
        say(e)
        emptyList()
    }

    private fun foldersFrom(f: suspend () -> List<CopilotFolder>, after: () -> Unit = {}) {
        viewModelScope.launch {
            try {
                folders = f()
                after()
            } catch (e: CoreException) {
                say(e)
            }
        }
    }

    /** Makes a folder. */
    fun addFolder(name: String) {
        if (name.isNotBlank()) foldersFrom({ core.addFolder(name.trim()) })
    }

    /** Renames a folder. */
    fun renameFolder(id: Long, name: String) {
        if (name.isNotBlank()) foldersFrom({ core.renameFolder(id, name.trim()) })
    }

    /** Deletes a folder; its chats stay, in no folder. */
    fun removeFolder(id: Long) = foldersFrom({ core.removeFolder(id) }) { reload() }

    /** Makes a folder a project, or changes one. */
    fun setProject(id: Long, instructions: String, files: List<Long>, done: () -> Unit) =
        foldersFrom({ core.setProject(id, instructions, files) }, done)

    /** A chat someone shared by link (its token), read only. */
    suspend fun shared(token: String): CopilotShared? = try {
        core.shared(token)
    } catch (e: CoreException) {
        say(e)
        null
    }

    // What the Copilot made, saving, attachments.

    /** A page's HTML (the result card's page). */
    suspend fun page(key: String): String? = try {
        core.page(key)
    } catch (e: CoreException) {
        say(e)
        null
    }

    /** A picture's file on the device. */
    suspend fun picture(key: String, dark: Boolean): String? = quiet { core.picture(key, dark) }

    /** A presentation's, report's or infographic's state. */
    suspend fun made(kind: String, key: String): CopilotMade? = quiet { core.made(kind, key) }

    /** A slide's picture (SVG) on the device. */
    suspend fun slide(key: String, n: Int, version: String): String? = quiet { core.slide(key, n.toUInt(), version) }

    /** An infographic's poster (SVG) on the device. */
    suspend fun poster(key: String): String? = quiet { core.poster(key) }

    /** Switches a presentation to another theme. */
    suspend fun retheme(key: String, theme: String): CopilotMade? = loud { core.retheme(key, theme) }

    /** A made thing's file (the .pptx, .docx, poster), for sharing. */
    suspend fun madeFile(kind: String, key: String, title: String): File? = loud { File(core.madeFile(kind, key, title)) }

    /** A picture's whole file, for sharing. */
    suspend fun pictureFile(key: String, title: String): File? = loud { File(core.pictureFile(key, title)) }

    /** Saves a made thing to Files; says where, with Show. */
    suspend fun saveMade(kind: String, key: String): CopilotSaved? = saving { core.saveMade(kind, key) }

    /** Saves a picture to Files. */
    suspend fun savePicture(key: String): CopilotSaved? = saving { core.savePicture(key) }

    /** Saves a page to Files. */
    suspend fun savePage(key: String): CopilotSaved? = saving { core.savePage(key) }

    /** Saves an answer (its run) with its sources to Files as [format]. */
    fun saveAnswer(run: Long, format: String) {
        val id = chat ?: return
        if (id == 0L) return
        viewModelScope.launch { saving { core.saveAnswer(id, run, format) } }
    }

    private suspend fun saving(save: suspend () -> CopilotSaved): CopilotSaved? = loud {
        save().also { told.tryEmit(Banner(it.path.substringAfterLast('/'), link = filesLink(it.path))) }
    }

    /** Attaches a file of Files (its id) to the next question. */
    fun attach(file: Long) {
        val target = composer
        viewModelScope.launch {
            try {
                val item = core.attach(file)
                if (target == composer) attached = attached + item else core.unattach(item.id)
            } catch (e: CoreException) {
                if (target == composer) say(e)
            }
        }
    }

    /** Uploads a file of the device ([copy], a copy the app made, removed
     *  once sent) to attach to the next question; Hearth keeps it in
     *  "Copilot uploads". */
    fun upload(copy: File, name: String, mime: String) {
        val target = composer
        uploading = uploading + name
        viewModelScope.launch {
            try {
                val item = core.upload(copy.path, name, mime)
                if (target == composer) attached = attached + item else core.unattach(item.id)
            } catch (e: CoreException) {
                if (target == composer) say(e)
            } finally {
                if (target == composer) uploading = uploading - name
                copy.delete()
            }
        }
    }

    /** Takes an attachment off. */
    fun unattach(a: CopilotAttachment) {
        val target = composer
        attached = attached - a
        viewModelScope.launch {
            try {
                core.unattach(a.id)
            } catch (e: CoreException) {
                if (target == composer) say(e)
            }
        }
    }

    /** An attached picture's preview on the device. */
    suspend fun preview(attachment: Long, side: Int = 256): String? = quiet { core.preview(attachment, side.toUInt()) }

    /** Tells a failure in its own words (read aloud's). */
    fun failed(words: String) {
        notices.tryEmit(Notice.Failure(words))
    }

    private suspend fun <T> quiet(f: suspend () -> T): T? = try {
        f()
    } catch (e: CoreException) {
        null
    }

    private suspend fun <T> loud(f: suspend () -> T): T? = try {
        f()
    } catch (e: CoreException) {
        say(e)
        null
    }

    private fun say(e: CoreException, read: Read? = null) {
        val w = e.words()
        // Offline is a state on a read, but a failed action needs a
        // message. The screen supplies the localised word for it.
        if (w.isEmpty() && e !is CoreException.Offline) return
        if (read != null) unsettled.add(read)
        notices.tryEmit(Notice.Failure(w, read))
    }

    private fun settle(read: Read) {
        when (read) {
            Read.HISTORY -> historyOffline = false
            Read.THREAD -> threadOffline = false
        }
        if (unsettled.remove(read)) notices.tryEmit(Notice.Settled(read))
    }

    private fun <T> ended(otherwise: T, f: () -> T): T = try {
        f()
    } catch (e: CoreException) {
        otherwise
    }

    /** What was just done: a file saved ([name], [link] shows it) or a
     *  chat deleted ([name], [undo] takes it back). */
    data class Banner(val name: String, val link: String? = null, val undo: Long? = null)

    companion object {
        /** How many chats the list reads from the device. */
        const val LISTED = 200

        /** How long Undo is offered before a deleted chat goes (the web's). */
        const val UNDO_MS = 7_000L

        /** Before the device has the settings: off, Summary, no models. */
        val NO_PREFS = CopilotPrefs(
            available = false, steps = CopilotSteps.SUMMARY, mine = "", models = emptyList(), images = false, pictures = false,
        )

        private val NO_CHANGE = CopilotChatChange(title = null, pinned = null, folder = null, archived = null)

        /** The span from a stream's update arriving to its frame drawn. */
        const val DRAWN_SPAN = "copilot-stream-drawn"

        /** The span from the Copilot's tap to its chats drawn. */
        const val LIST_SPAN = "copilot-list"
    }
}
