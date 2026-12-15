package com.danvics.hearth.tasks

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.danvics.hearth.app.words
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.QuickReading
import com.danvics.hearth.core.TaskDetail
import com.danvics.hearth.core.TaskEditArg
import com.danvics.hearth.core.TaskGroupKind
import com.danvics.hearth.core.TaskRow
import com.danvics.hearth.core.TaskSectionRename
import com.danvics.hearth.core.TaskSortArg
import com.danvics.hearth.core.TaskViewArg
import com.danvics.hearth.core.TaskViewData
import com.danvics.hearth.core.TasksNav
import com.danvics.hearth.platform.TasksEvents
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * Tasks, native (Hearth's Tasks on the web: Inbox, lists and sections,
 * Todoist's quick add). Everything is read from the core's store, on the
 * main thread and at once (a view is a few milliseconds), so the first
 * frame has the rows; a change is made on the device and shown before
 * Hearth hears of it (the core's outbox sends it, offline too). The core
 * says when Hearth's tasks changed ([TasksEvents.changed]) and the view
 * is read again.
 *
 * Quick add asks Hearth to read the line as it is typed ([reading]: the
 * date, list, section, labels and priority, highlighted in the field), a
 * moment after typing stops; Enter adds with that reading, or with the
 * line as typed when Hearth could not be asked (offline: Hearth reads it
 * when it is sent).
 *
 * [clock] gives now, the time zone's offset and its name.
 */
class TasksModel(
    val core: HearthInterface,
    private val events: TasksEvents,
    private val clock: Clock = Clock.System,
) : ViewModel() {
    /** The view shown. */
    var view by mutableStateOf<TaskViewArg>(TaskViewArg.Today)
        private set

    /** Its order (a list's; Today and Upcoming are by due whatever it is). */
    var sort by mutableStateOf(TaskSortArg.MANUAL)
        private set

    /** Finished tasks shown under the open ones. */
    var showDone by mutableStateOf(false)
        private set

    /** The view's headings and rows. */
    var data by mutableStateOf(TaskViewData(emptyList(), 0u, 0u))
        private set

    /** The Inbox, the lists and the views' counts. */
    var nav by mutableStateOf(TasksNav(null, emptyList(), 0u, 0u, 0u, 0u, 0L))
        private set

    /** The task open in its sheet (its id), or null. */
    var open by mutableStateOf<String?>(null)
        private set

    /** The open task's fields, read from the device. */
    var detail by mutableStateOf<TaskDetail?>(null)
        private set

    /** The quick-add line typed so far. */
    var quick by mutableStateOf("")
        private set

    /** Hearth's reading of [quick] (null: not read yet, or offline). */
    var reading by mutableStateOf<QuickReading?>(null)
        private set

    /** The task quick add made last (its id, following a rename to
     *  Hearth's): the list brings its row into sight, and that row's
     *  first drawing ends the quick add's span. */
    var added by mutableStateOf<String?>(null)
        private set

    /** Quick adds made so far: the list brings each new row into sight
     *  once (a reload later leaves the scroll as the person left it). */
    var adds by mutableStateOf(0)
        private set

    /** Hearth could not be reached at the last refresh. */
    var offline by mutableStateOf(false)
        private set

    private val problems = MutableSharedFlow<String>(extraBufferCapacity = 4)

    /** Refusals and failures, for the snackbar. */
    val problem: SharedFlow<String> = problems.asSharedFlow()

    private var parsing: Job? = null

    init {
        reload()
        refresh()
        viewModelScope.launch { events.changed.collect { reload() } }
        // A task made here got Hearth's id: its open sheet follows it.
        viewModelScope.launch {
            events.renamed.collect { (from, to) ->
                if (open == from) open = to
                if (added == from) added = to
                reload()
            }
        }
        viewModelScope.launch { events.refused.collect { problems.tryEmit(it) } }
    }

    /** The view's name for its title (null: the screen's own word). */
    val viewName: String?
        get() = (view as? TaskViewArg.List)?.let { v -> listName(v.id) }

    /** A list's name, the Inbox's among them. */
    fun listName(id: Long): String? = (listOfNotNull(nav.inbox) + nav.lists).firstOrNull { it.id == id }?.name

    /** The sections of the list shown ([TaskViewArg.List] only). */
    val sections: List<String>
        get() = (view as? TaskViewArg.List)?.let { v -> (listOfNotNull(nav.inbox) + nav.lists).firstOrNull { it.id == v.id }?.sections } ?: emptyList()

    /** Shows [v]. */
    fun show(v: TaskViewArg) {
        view = v
        reload()
    }

    /** Orders the view by [s]. */
    fun sortBy(s: TaskSortArg) {
        sort = s
        reload()
    }

    /** Shows or hides the finished tasks. */
    fun showFinished(on: Boolean) {
        showDone = on
        reload()
    }

    /** Reads the view, the side bar and the open task from the device. */
    fun reload() {
        val nowMs = clock.now()
        val zone = clock.offsetMinutes(nowMs)
        nav = ended(nav) { core.tasksNav(nowMs, zone) }
        // A list gone (deleted on the web, or no longer shared): back to Today.
        val v = view
        if (v is TaskViewArg.List && nav.inbox != null && listName(v.id) == null) view = TaskViewArg.Today
        data = ended(data) { core.tasksView(view, sort, showDone, nowMs, zone) }
        open?.let { id ->
            detail = ended(null) { core.tasksDetail(id, nowMs, zone) }
            if (detail == null) open = null
        }
    }

    /** Sends what is waiting and reads Hearth's tasks (the start, a pull). */
    fun refresh() {
        viewModelScope.launch {
            try {
                withContext(Dispatchers.IO) { core.tasksRefresh() }
                offline = false
            } catch (e: CoreException.Offline) {
                offline = true
            } catch (e: CoreException) {
                say(e)
            }
            reload()
        }
    }

    // --- Quick add ----------------------------------------------------

    /** The list a line typed here goes to when it names none (0: Hearth's
     *  default list). */
    private val here: Long
        get() = (view as? TaskViewArg.List)?.id ?: 0L

    /** The quick-add line changed: Hearth reads it a moment after typing
     *  stops (the reading of older text is dropped). */
    fun typed(text: String) {
        quick = text
        parsing?.cancel()
        if (reading?.text != text) reading = null
        if (text.isBlank()) return
        parsing = viewModelScope.launch {
            delay(PARSE_AFTER_MS)
            val nowMs = clock.now()
            val r = try {
                withContext(Dispatchers.IO) { core.tasksParse(text, here, clock.zone(), nowMs, clock.offsetMinutes(nowMs)) }
            } catch (e: CoreException) {
                // Offline or refused: the line is added as typed.
                return@launch
            }
            if (quick == text) reading = r
        }
    }

    /**
     * Adds the line typed (under [section] of the list shown): on the
     * device and in the view at once, sent by the core. Answers the new
     * task's id, or null when the line is empty or the core refused.
     */
    fun add(section: String = ""): String? {
        val text = quick.trim()
        if (text.isEmpty()) return null
        parsing?.cancel()
        val nowMs = clock.now()
        val r = reading?.takeIf { it.text == quick }?.copy(text = text)
        val id = try {
            core.tasksQuickAdd(text, view, section, clock.zone(), r, nowMs, clock.offsetMinutes(nowMs))
        } catch (e: CoreException) {
            say(e)
            return null
        }
        quick = ""
        reading = null
        reload()
        added = id
        adds++
        return id
    }

    /** [id]'s place among the list's items as the screen lays them out
     *  (each group's heading, unless plain, then its rows), or null when
     *  the view does not show it. */
    fun itemIndex(id: String): Int? {
        var i = 0
        for (g in data.groups) {
            if (g.kind != TaskGroupKind.Plain) i++
            for (row in g.rows) {
                if (row.id == id) return i
                i++
            }
        }
        return null
    }

    // --- Tasks --------------------------------------------------------

    /** Opens [id]'s sheet (null closes it). */
    fun openTask(id: String?) {
        open = id
        val nowMs = clock.now()
        detail = id?.let { ended(null) { core.tasksDetail(it, nowMs, clock.offsetMinutes(nowMs)) } }
    }

    /** Completes [row] (its open subtasks with it) or opens it again. */
    fun complete(row: TaskRow, done: Boolean) = change { core.tasksComplete(row.id, done, done, clock.now()) }

    /** Changes the task [id]'s fields ([TaskEditArg]: null keeps one, ""
     *  clears it). */
    fun update(id: String, edit: TaskEditArg) = change { core.tasksUpdate(id, edit.copy(zone = clock.zone())) }

    /** Moves the task [id] (and its subtasks) to [list]. */
    fun move(id: String, list: Long) = change { core.tasksMove(id, list) }

    /** Deletes the task [id] and its subtasks. */
    fun delete(id: String) {
        if (open == id) openTask(null)
        change { core.tasksDelete(id) }
    }

    /** Adds a section at the end of the list shown. */
    fun addSection(name: String) {
        val v = view as? TaskViewArg.List ?: return
        val n = name.trim()
        if (n.isEmpty() || n in sections) return
        change { core.tasksSetSections(v.id, sections + n, emptyList()) }
    }

    /** Renames a section of the list shown; its tasks go with it. */
    fun renameSection(from: String, to: String) {
        val v = view as? TaskViewArg.List ?: return
        val n = to.trim()
        if (n.isEmpty() || n == from || n in sections) return
        change { core.tasksSetSections(v.id, sections.map { if (it == from) n else it }, listOf(TaskSectionRename(from, n))) }
    }

    /** Removes a section of the list shown; its tasks stay, under none. */
    fun removeSection(name: String) {
        val v = view as? TaskViewArg.List ?: return
        change { core.tasksSetSections(v.id, sections - name, emptyList()) }
    }

    /** A change on the device (the core's store, synchronous), then the
     *  view read again so the next frame shows it. */
    private inline fun change(block: () -> Unit) {
        try {
            block()
        } catch (e: CoreException) {
            say(e)
        }
        reload()
    }

    private fun say(e: CoreException) {
        val w = e.words()
        if (w.isNotEmpty()) problems.tryEmit(w)
    }

    /** [read], or [empty] once the session has ended under it. */
    private inline fun <T> ended(empty: T, read: () -> T): T = try {
        read()
    } catch (e: CoreException) {
        empty
    }

    /** Now, the time zone's offset (minutes east of UTC) at a moment, and
     *  its IANA name (Hearth reads quick-add dates in it). */
    interface Clock {
        fun now(): Long
        fun offsetMinutes(at: Long): Int
        fun zone(): String

        object System : Clock {
            override fun now(): Long = java.lang.System.currentTimeMillis()
            override fun offsetMinutes(at: Long): Int = java.util.TimeZone.getDefault().getOffset(at) / 60_000
            override fun zone(): String = java.util.TimeZone.getDefault().id
        }
    }

    companion object {
        /** Typing stopped this long: Hearth reads the line. */
        const val PARSE_AFTER_MS = 120L

        /** A view's read from the device to its first rows drawn (the
         *  screen starts and ends it: the model has no Android clock). */
        const val LIST_SPAN = "tasks-list-first-rows"

        /** Enter in quick add to the new row drawn. */
        const val QUICK_SPAN = "tasks-quick-add"
    }
}
