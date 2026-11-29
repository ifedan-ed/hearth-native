package com.danvics.hearth.tasks

import android.util.Log
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.danvics.hearth.app.words
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.TaskInfo
import com.danvics.hearth.core.TaskListInfo
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** What the Tasks screen shows. */
data class TasksState(
    /** The task lists. */
    val lists: List<TaskListInfo> = emptyList(),
    /** The list shown; null: all. */
    val list: Long? = null,
    /** The tasks of the lists shown. */
    val tasks: List<TaskInfo> = emptyList(),
    /** Read from Hearth at least once. */
    val known: Boolean = false,
    /** A read or a change in progress. */
    val busy: Boolean = false,
    /** What went wrong, in Hearth's words (empty: not reachable); null: nothing. */
    val problem: String? = null,
    /** The last change was refused as the task changed elsewhere. */
    val stale: Boolean = false,
)

/**
 * The Tasks screen (Android has no system store for tasks; Apple's
 * Reminders reads the same lists over CalDAV): Hearth's task lists and
 * tasks through the core's Tasks calls. Every change carries the task's
 * ETag; one refused as changed elsewhere reads the lists again and says
 * so, rather than overwriting.
 */
class TasksModel(private val core: HearthInterface) : ViewModel() {
    private val state = MutableStateFlow(TasksState())

    /** The current state. */
    val tasks: StateFlow<TasksState> = state.asStateFlow()

    init {
        refresh()
    }

    /** Reads the lists and tasks again. */
    fun refresh() = run { reload() }

    private suspend fun reload() {
        val lists = core.taskLists()
        val list = state.value.list?.takeIf { id -> lists.any { it.id == id } }
        val tasks = core.tasks(listOfNotNull(list))
        state.update { it.copy(lists = lists, list = list, tasks = tasks, known = true) }
    }

    /** Shows one list (null: all). */
    fun show(list: Long?) {
        state.update { it.copy(list = list) }
        refresh()
    }

    /** Adds a task to the list shown (or the first one may write to). */
    fun create(summary: String, due: String) = run {
        val list = state.value.list ?: state.value.lists.firstOrNull { it.writable }?.id ?: return@run
        val made = core.taskCreate(list, summary.trim(), due)
        state.update { it.copy(tasks = it.tasks + made) }
    }

    /** Marks a task done or open. */
    fun setDone(t: TaskInfo, done: Boolean) = run {
        val changed = core.taskSetDone(t, done)
        state.update { s -> s.copy(tasks = s.tasks.map { old -> changed.firstOrNull { it.list == old.list && it.uri == old.uri } ?: old } + changed.filter { c -> s.tasks.none { it.list == c.list && it.uri == c.uri } }) }
    }

    /** Saves a task's title, notes and due date. */
    fun save(t: TaskInfo, summary: String, notes: String, due: String) = run {
        val saved = core.taskUpdate(t, summary.trim(), notes, due)
        state.update { s -> s.copy(tasks = s.tasks.map { if (it.list == saved.list && it.uri == saved.uri) saved else it }) }
    }

    /** Removes a task and its subtasks. */
    fun delete(t: TaskInfo) = run {
        core.taskDelete(t)
        state.update { s -> s.copy(tasks = s.tasks.filter { !(it.list == t.list && it.uri == t.uri) && it.parent != t.uid }) }
    }

    /** Runs a core call, with the screen's busy, problem and stale states. */
    private fun run(block: suspend () -> Unit) {
        viewModelScope.launch {
            state.update { it.copy(busy = true, problem = null, stale = false) }
            try {
                block()
                state.update { it.copy(busy = false) }
            } catch (e: CoreException.Refused) {
                if (e.status.toInt() == 412) {
                    state.update { it.copy(busy = false, stale = true) }
                    try {
                        reload()
                    } catch (again: CoreException) {
                        state.update { it.copy(problem = again.words()) }
                    }
                } else {
                    state.update { it.copy(busy = false, problem = e.words()) }
                }
            } catch (e: CoreException) {
                Log.w("hearth.tasks", "call", e)
                state.update { it.copy(busy = false, problem = e.words()) }
            }
        }
    }
}
