package com.danvics.hearth.notes

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.width
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.app.Timings
import com.danvics.hearth.core.NoteScopeArg
import com.danvics.hearth.core.NoteTagRenamed
import com.danvics.hearth.platform.NotesEvents
import com.danvics.hearth.ui.EmptyState

/** From this width the folders get a pane of their own beside the list
 *  and the note (a tablet in landscape). */
private val THREE_PANES = 1100.dp

/**
 * Notes, native (docs/plans/native-everything.md, section 4). Phones, as
 * Apple Notes: the folders first, a folder's list over them, the note
 * over the list (the shell's foot hides under a note). Tablets: the list and the note side by side, with the
 * folders as a third pane when there is room (Apple Notes on an iPad).
 * A tablet too narrow for two panes ([wide] false, [ownNew] true) is
 * laid out as a phone, with the list's own New button since the shell
 * has none there. [bottom] is the room the phones' floating bar takes
 * under the list. [onCapture] shows Quick capture's sheet (in Notes'
 * bars: Files' New no longer holds it, Maintainer, 2026-12-10).
 */
@Composable
fun NotesPlace(
    model: NotesModel,
    events: NotesEvents,
    wide: Boolean,
    ownNew: Boolean,
    bottom: Dp,
    account: (@Composable () -> Unit)?,
    onProblem: (String) -> Unit,
    onCapture: () -> Unit,
) {
    var folders by rememberSaveable { mutableStateOf(false) }
    val open = model.open
    // The lists on screen (a phone's note covers them): Hearth's changes
    // show in them by themselves.
    val listsShown = wide || open == null
    DisposableEffect(listsShown) {
        model.watchLists(listsShown)
        onDispose { model.watchLists(false) }
    }
    // Said over whichever of the screens shows.
    LaunchedEffect(model) { model.problem.collect(onProblem) }
    val resources = LocalResources.current
    LaunchedEffect(model, resources) { model.tagRenamed.collect { (tag, done) -> onProblem(renamedWords(resources, tag, done)) } }
    if (!wide) {
        // As Apple Notes: the folders first; a folder's list over them,
        // with the up arrow and the system's back to return; a note over
        // the list (or over the folders, when made from there).
        var listed by rememberSaveable { mutableStateOf(false) }
        SideEffect { model.atFolders = !listed }
        LaunchedEffect(model) { model.diaryMade.collect { listed = true } }
        when {
            open != null -> key(model.opened) {
                NoteEditorScreen(model, events, open, model.fresh == open, onBack = { model.openNote(null) }, onProblem = onProblem, onTag = { tag ->
                    model.leaveForTag(tag, listed)
                    listed = true
                })
            }
            listed -> {
                // A tag's pages opened from a note go back to it.
                val back = { listed = model.backToNote() ?: false }
                BackHandler(onBack = back)
                NotesList(model, null, onFolders = back, bottom = bottom, account = account, onNew = if (ownNew) ({ model.newNote() }) else null, onCapture = onCapture)
            }
            else -> {
                // The list's budget runs from the folder's tap (the first
                // rows drawn within 100 ms), as from the tab's on tablets.
                FoldersList(model, onPick = { s -> Timings.start(NotesModel.LIST_SPAN); model.show(s); listed = true }, onBack = null, account = account, root = true, onNew = if (ownNew) ({ model.newNote() }) else null, onCapture = onCapture)
            }
        }
        return
    }
    SideEffect { model.atFolders = false }
    LaunchedEffect(model) { model.diaryMade.collect { folders = false } }
    BoxWithConstraints(Modifier.fillMaxSize().testTag("notes-panes")) {
        val three = maxWidth >= THREE_PANES
        Row(Modifier.fillMaxSize()) {
            if (three) {
                Box(Modifier.width(260.dp).fillMaxHeight()) { FoldersList(model, onPick = model::show, onBack = null, account = null) }
                VerticalDivider(color = MaterialTheme.colorScheme.outlineVariant)
            }
            Box(Modifier.width(if (three) 340.dp else 320.dp).fillMaxHeight()) {
                if (!three && folders) {
                    BackHandler { folders = false }
                    FoldersList(model, onPick = { s -> model.show(s); folders = false }, onBack = { folders = false }, account = null)
                } else {
                    NotesList(model, open, onFolders = if (three) null else ({ folders = true }), bottom = 0.dp, account = null, onNew = { model.newNote() }, onCapture = onCapture, leadBeside = true)
                }
            }
            VerticalDivider(color = MaterialTheme.colorScheme.outlineVariant)
            Box(Modifier.weight(1f).fillMaxHeight()) {
                if (open != null) {
                    key(model.opened) { NoteEditorScreen(model, events, open, model.fresh == open, onBack = null, onProblem = onProblem, onTag = { model.show(NoteScopeArg.Tag(it)); folders = false }) }
                } else {
                    EmptyState(R.drawable.ic_app_notes, stringResource(R.string.no_note_open))
                }
            }
        }
    }
}

/** What renaming [tag] came to: the pages changed, and those that keep it
 *  (the person may only read them). */
private fun renamedWords(resources: android.content.res.Resources, tag: String, done: NoteTagRenamed): String {
    val (changed, kept) = done.changed.toInt() to done.skipped.toInt()
    val words = resources.getQuantityString(R.plurals.pages_changed, changed, changed)
    return if (kept == 0) words else "$words, " + resources.getQuantityString(R.plurals.pages_kept, kept, kept, tag)
}
