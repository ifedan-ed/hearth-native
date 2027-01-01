package com.danvics.hearth.notes

import com.danvics.hearth.platform.rememberCameraShot
import com.danvics.hearth.shared.R as SharedR
import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.TextFieldBuffer
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import androidx.core.content.FileProvider
import com.danvics.hearth.R
import com.danvics.hearth.app.Timings
import com.danvics.hearth.app.words
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.NoteEditorInterface
import com.danvics.hearth.core.NoteLineKind
import com.danvics.hearth.files.Scans
import com.danvics.hearth.files.rememberScanner
import com.danvics.hearth.platform.NotesEvents
import com.danvics.hearth.ui.hearthColours
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.filterNotNull
import androidx.compose.runtime.snapshotFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File

/** The title's key in [Fields] (lines' and cells' keys start at 1). */
private const val TITLE = 0L

/** How many frames a caret's move waits for its line's field. */
private const val FOCUS_FRAMES = 10

/** Typing stopped this long: the tags in the text are read again. */
private const val TAGS_AFTER_MS = 400L

/**
 * An open note, full page (Apple Notes' editor in Material's terms): the
 * title in the title style, then the page's lines, edited in place; back,
 * share and More above, and the round accent Done while typing; the
 * format bar floating over the keyboard.
 *
 * The page's work (`NoteEditor.run`: sync, sending each edit, others'
 * updates, saves) runs in the process's [NotesEvents.pageWork] from the
 * moment it opens, started again while the page is open should it end
 * ([runWhileOpen]); leaving closes the page and the run ends after
 * sending and saving what is left. [onBack] is null beside the list on a
 * tablet; [onTag] shows a tag's pages.
 */
@Composable
fun NoteEditorScreen(notes: NotesModel, events: NotesEvents, id: String, fresh: Boolean, onBack: (() -> Unit)?, onProblem: (String) -> Unit, onTag: (String) -> Unit) {
    val core = notes.core
    val editor = remember {
        try {
            core.notesOpen(id)
        } catch (e: CoreException) {
            null
        }
    }
    if (editor == null) {
        LaunchedEffect(Unit) { notes.openNote(null) }
        return
    }
    DisposableEffect(editor) {
        val open = java.util.concurrent.atomic.AtomicBoolean(true)
        val run = events.pageWork.launch { runWhileOpen(open = open::get) { editor.run() } }
        onDispose {
            open.set(false)
            editor.closePage()
            // The list shows the note as it now is (or without it, dropped empty).
            run.invokeOnCompletion { notes.reloadSoon() }
            notes.reload()
        }
    }
    val page = remember(editor) { PageModel(editor) }
    LaunchedEffect(editor) {
        page.takeRemote()
        events.pageChanged.collect { if (it == editor.id()) page.takeRemote() }
    }
    Editor(notes, editor, page, events, fresh, onBack, onProblem, onTag)
}

@OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
@Composable
private fun Editor(
    notes: NotesModel,
    editor: NoteEditorInterface,
    page: PageModel,
    events: NotesEvents,
    fresh: Boolean,
    onBack: (() -> Unit)?,
    onProblem: (String) -> Unit,
    onTag: (String) -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val focusManager = LocalFocusManager.current
    val type = pageType()
    val fields = remember { Fields() }
    val files = remember(editor) { PageFiles(notes.core, editor) }
    val list = rememberLazyListState()
    val title = remember(editor) { TextFieldState(editor.title()) }
    // A diary's day is headed by its written date, which nobody types.
    val heading = remember(editor, notes.revision) { DiaryDays.label(rowOf(notes, editor).day) }
    val titleFocus = remember { FocusRequester() }
    var focused by remember { mutableStateOf<Long?>(null) }
    var formatOpen by remember { mutableStateOf(false) }
    var attach by remember { mutableStateOf(false) }
    var more by remember { mutableStateOf(false) }
    var moving by remember { mutableStateOf(false) }
    var addingTag by remember { mutableStateOf(false) }
    var blockMenu by remember { mutableStateOf<Line?>(null) }
    var drawing by remember { mutableStateOf<String?>(null) }
    // Each numbered item's number, by key. Read through a derived state per
    // line (below), so a keystroke redraws only the line typed in, never
    // every line on the screen.
    val numbers = remember(page) { derivedStateOf { numbersByKey(page.lines) } }
    val editing = WindowInsets.isImeVisible || focused != null
    val columnDp = LocalConfiguration.current.screenWidthDp.coerceAtMost(PAGE_MAX.value.toInt()) - 40

    /** The line the bar acts on: the caret's line, else the last line. */
    fun target(): Target? {
        val k = focused?.takeIf { it != TITLE && page.line(it) != null } ?: page.lines.lastOrNull { it.hasText }?.key ?: return null
        val sel = fields.stateOrNull(k)?.selection ?: TextRange(0)
        return Target(k, sel.min, sel.max)
    }

    // The caret goes where the model asks (a split, a join, a new line):
    // the line scrolled into view first, so its field exists, and asked
    // again over a few frames until the field is there to take it. One
    // request at a time, each cleared when done (clearing it before would
    // cancel the work under way).
    LaunchedEffect(page) {
        snapshotFlow { page.focus }.filterNotNull().collect { f ->
            if (drawing != null) {
                // Drawing: the keyboard stays down; the caret waits.
            } else if (f.title) {
                title.caretTo(if (f.caret == Int.MAX_VALUE) title.text.length else f.caret)
                runCatching { titleFocus.requestFocus() }
            } else {
                val index = page.lines.indexOfFirst { it.key == f.key || it.table.any { row -> row.any { c -> c.key == f.key } } }
                if (index >= 0 && list.layoutInfo.visibleItemsInfo.none { it.key == page.lines[index].key }) list.scrollToItem(index + 1)
                for (frame in 0 until FOCUS_FRAMES) {
                    withFrameNanos { }
                    val state = fields.stateOrNull(f.key) ?: continue
                    state.caretTo(if (f.caret == Int.MAX_VALUE) state.text.length else f.caret)
                    if (runCatching { fields.requester(f.key).requestFocus() }.isSuccess) break
                }
            }
            page.focus = null
        }
    }
    // The tags in the text, once typing pauses, and what the lists' reading
    // brought (tags put on elsewhere).
    LaunchedEffect(page, notes.revision) {
        snapshotFlow { page.lines.toList() }.collectLatest {
            delay(TAGS_AFTER_MS)
            page.readTags()
        }
    }
    // A new note opens with the caret in its title.
    LaunchedEffect(Unit) { if (fresh) page.focus = Focus(TITLE, 0, title = true) }

    // Attachments: chosen, copied beside the page through the core, and
    // put in after the caret's line.
    val waits = stringResource(R.string.note_file_waits)
    fun attachUris(uris: List<Uri>) {
        val after = target()?.key
        scope.launch {
            // All kept before the first is sent: what this screen does not
            // get to is sent later by the core.
            val kept = withContext(Dispatchers.IO) { uris.map { keepFile(context, notes, editor, it) } }
            for (file in kept) {
                when (val made = if (file is Added.Kept) sendFile(notes, file) else file) {
                    is Added.Line -> page.insertBlock(after, made.line.copy(key = page.newKey()))
                    is Added.Kept, Added.Waits -> onProblem(waits)
                    is Added.Failed -> if (made.words.isNotEmpty()) onProblem(made.words)
                }
            }
        }
    }
    // A paste in the title ([TITLE]) or a line: a picture copied whole is
    // attached; words are read by the core as the web reads a paste (a
    // table or Markdown by Hearth, formatted HTML by the web editor's
    // rules, else and with [plain] the text as it is) and put in where
    // the selection then is.
    fun paste(key: Long, clip: Clip, plain: Boolean) {
        if (!clip.hasWords) return attachUris(clip.files)
        scope.launch {
            val lines = notes.core.notesReadPaste(clip.text, if (plain) "" else clip.html, plain)
            if (key == TITLE) {
                val sel = title.selection
                val (words, caret) = page.pasteTitle(title.text.toString(), sel.min, sel.max, lines)
                title.edit {
                    replace(0, length, words)
                    selection = TextRange(caret.coerceIn(0, length))
                }
                editor.setTitle(words)
                notes.titled(editor.id(), words)
            } else {
                val sel = fields.stateOrNull(key)?.selection ?: return@launch
                page.paste(key, sel.min, sel.max, lines, clip.text)
            }
        }
    }
    val photos = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia()) { attachUris(it) }
    val documents = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { attachUris(it) }
    var shot by rememberCameraShot()
    val taken: (Boolean) -> Unit = taken@{ ok ->
        val f = shot ?: return@taken
        shot = null
        if (ok && f.length() > 0) attachUris(listOf(Uri.fromFile(f))) else f.delete()
    }
    val camera = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture(), taken)
    // A scan in a note: its pages as one PDF (the core's), attached.
    val scanner = rememberScanner(
        onScanned = { scan ->
            scope.launch {
                runCatching { Scans.pdf(context, scan) }
                    .onSuccess { attachUris(listOf(Uri.fromFile(it))) }
                    .onFailure { onProblem(it.message.orEmpty()) }
            }
        },
        onFailed = { if (it.isNotEmpty()) onProblem(it) },
    )

    fun newDrawing() {
        val after = target()?.key
        scope.launch {
            val src = try {
                withContext(Dispatchers.IO) { notes.core.notesNewInk(editor.id(), columnDp.toDouble()) }
            } catch (e: CoreException) {
                onProblem(e.words())
                return@launch
            }
            page.insertBlock(after, Line(page.newKey(), NoteLineKind.INK, src = src))
            drawing = src
        }
    }

    onBack?.let { back -> BackHandler(enabled = drawing == null) { back() } }

    Box(Modifier.fillMaxSize().testTag("note-editor")) {
        // Give the list the space left above the tools. Padding the
        // scrollable content alone still lets a focused line sit under
        // the bar when the keyboard opens or the tools change height.
        Column(Modifier.fillMaxSize().imePadding().navigationBarsPadding()) {
            TopBar(
                onBack = onBack,
                editing = editing,
                undo = if (page.canEdit && (editing || page.canUndo || page.canRedo)) page else null,
                onShare = { shareNote(context, notes.core, rowOf(notes, editor), plainText(heading ?: title.text.toString(), page.lines)) },
                onMore = { more = true },
                onDone = {
                    formatOpen = false
                    focusManager.clearFocus()
                    focused = null
                },
            )
            Box(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.TopCenter) {
                LazyColumn(
                    state = list,
                    modifier = Modifier
                        .widthIn(max = PAGE_MAX)
                        .fillMaxSize()
                        .drawWithContent {
                            drawContent()
                            Timings.end(NotesModel.OPEN_SPAN)
                        }
                        .testTag("note-lines"),
                ) {
                    // The title and the tags are one item: the lines' places
                    // in the list count on it.
                    item(key = "title") {
                        if (heading != null) DayHeading(heading, type) else TitleField(title, editor, page, type, titleFocus, onTitle = { notes.titled(editor.id(), it) }, onPaste = { clip, plain -> paste(TITLE, clip, plain) }) { focused = TITLE }
                        NoteTagBar(page, onTag, onAdd = { addingTag = true }, onRemove = { notes.removeTag(page, it) })
                    }
                    items(page.lines, key = { it.key }, contentType = { if (it.hasText) 0 else it.kind.ordinal + 1 }) { line ->
                        val n by remember(line.key) { derivedStateOf { numbers.value[line.key] ?: 0 } }
                        if (line.hasText) {
                            TextLine(line, n, page, fields, type, ::paste) { focused = it }
                        } else {
                            BlockLine(line, page, fields, files, type, focused, { focused = it }, onDraw = { drawing = it.src }, onMenu = { blockMenu = it })
                        }
                    }
                    item(key = "end") {
                        // A tap after the last line puts the caret there.
                        // Even at the end of a short landscape viewport,
                        // leave space for the actual note above this target.
                        Box(
                            Modifier.fillMaxWidth().fillParentMaxHeight(0.35f).clickable(interactionSource = remember { MutableInteractionSource() }, indication = null) {
                                if (!page.canEdit) return@clickable
                                val last = page.lines.lastOrNull()
                                if (last != null && last.hasText) page.focus = Focus(last.key, Int.MAX_VALUE) else page.insertBlock(last?.key, Line(page.newKey(), NoteLineKind.PARAGRAPH))
                            }.testTag("page-end"),
                        )
                    }
                }
            }
            if (page.canEdit) {
                Column(
                    Modifier.align(Alignment.CenterHorizontally).widthIn(max = PAGE_MAX).fillMaxWidth().padding(horizontal = 12.dp, vertical = 8.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    if (formatOpen) {
                        val t = target()
                        // Measure the bar first. In a short landscape window
                        // keep space for the caret and scroll just the panel.
                        BoxWithConstraints(Modifier.weight(1f, fill = false)) {
                            val lineSpace = minOf(64.dp, maxHeight / 2)
                            FormatPanel(page, t, t?.let { page.line(it.key) }, type, Modifier.heightIn(max = maxHeight - lineSpace))
                        }
                    }
                    FormatBar(
                        formatOpen = formatOpen,
                        onFormat = { formatOpen = !formatOpen },
                        onChecklist = {
                            val t = target()
                            if (t != null) page.toggleList(t.key, NoteLineKind.TASK) else page.insertBlock(null, Line(page.newKey(), NoteLineKind.TASK, depth = 1))
                        },
                        onTable = { page.insertBlock(target()?.key, page.newTable()) },
                        onAttach = { attach = true },
                        onDraw = ::newDrawing,
                    )
                }
            }
        }
        drawing?.let { src ->
            // The keyboard goes while drawing (the tools sit at the foot).
            LaunchedEffect(src) {
                formatOpen = false
                focusManager.clearFocus()
                focused = null
            }
            InkScreen(notes.core, files, src, events.pageWork, onProblem) { drawing = null }
        }
    }

    if (attach) {
        AttachSheet(
            onDismiss = { attach = false },
            onPhotos = { photos.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo)) },
            onCamera = {
                val dir = File(context.cacheDir, "camera").apply { mkdirs() }
                val f = File(dir, "IMG_${System.currentTimeMillis()}.jpg").also { shot = it }
                val seam = com.danvics.hearth.files.TestSeams.takePhoto
                if (seam != null) taken(seam(f)) else camera.launch(FileProvider.getUriForFile(context, context.packageName + ".camera", f))
            },
            onScan = scanner,
            onFile = { documents.launch(arrayOf("*/*")) },
        )
    }
    blockMenu?.let { b -> BlockSheet(onDismiss = { blockMenu = null }, onRemove = { page.remove(b.key) }) }
    if (more) {
        val row = rowOf(notes, editor)
        NoteSheet(
            row,
            onDismiss = { more = false },
            onPin = { notes.pin(row, !row.pinned) },
            onMove = { moving = true },
            onShare = { shareNote(context, notes.core, row, plainText(heading ?: title.text.toString(), page.lines)) },
            onDelete = { notes.delete(row) },
        )
    }
    if (addingTag) {
        AddTagDialog(page, onDone = { addingTag = false; notes.addTag(page, it) }, onDismiss = { addingTag = false })
    }
    if (moving) {
        val row = rowOf(notes, editor)
        MoveSheet(notes.books, row.sectionId, onDismiss = { moving = false }) { notes.move(row, it) }
    }
}

/** The open note's row (for its sheet), from the device. */
private fun rowOf(notes: NotesModel, editor: NoteEditorInterface): com.danvics.hearth.core.NoteRow {
    val now = System.currentTimeMillis()
    val zone = java.util.TimeZone.getDefault().getOffset(now) / 60_000
    return try {
        notes.core.notesRow(editor.id(), now, zone)
    } catch (e: CoreException) {
        null
    } ?: com.danvics.hearth.core.NoteRow(
        id = editor.id(), title = editor.title(), snippet = "", updatedMs = now, createdMs = now, sectionId = 0, section = "",
        notebookId = 0, notebook = "", pinned = false, group = com.danvics.hearth.core.NoteGroup.Today, stamp = com.danvics.hearth.core.NoteStamp.TIME,
    )
}

/** The editor's bar: Material's top app bar on the page's colour, plain
 *  icon buttons (back on phones; share, more), and Done (a check in the
 *  accent) while typing. */
@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
@Composable
private fun TopBar(onBack: (() -> Unit)?, editing: Boolean, undo: PageModel?, onShare: () -> Unit, onMore: () -> Unit, onDone: () -> Unit) {
    val bg = MaterialTheme.colorScheme.background
    androidx.compose.material3.TopAppBar(
        title = {},
        navigationIcon = { if (onBack != null) BarIcon(R.drawable.ic_arrow_back, stringResource(SharedR.string.back), "note-back", onClick = onBack) },
        actions = {
            // Undo and Redo while the page is edited (or has a step to
            // take), each dimmed with nothing to take.
            if (undo != null) {
                BarIcon(R.drawable.ic_undo, stringResource(R.string.undo), "note-undo", enabled = undo.canUndo) { undo.undo() }
                BarIcon(R.drawable.ic_redo, stringResource(R.string.redo), "note-redo", enabled = undo.canRedo) { undo.redo() }
            }
            BarIcon(R.drawable.ic_share, stringResource(R.string.share), "note-share", onClick = onShare)
            BarIcon(R.drawable.ic_more, stringResource(R.string.more), "note-more", onClick = onMore)
            if (editing) BarIcon(R.drawable.ic_check, stringResource(R.string.done), "note-done", tint = MaterialTheme.colorScheme.primary, onClick = onDone)
        },
        colors = androidx.compose.material3.TopAppBarDefaults.topAppBarColors(containerColor = bg, scrolledContainerColor = bg),
    )
}

/** The title's typing: Return goes to the first line; anything else
 *  renames the page (the core sends it with the next save). */
private class TitleInput(private val editor: NoteEditorInterface, private val page: PageModel, private val onTitle: (String) -> Unit) : InputTransformation {
    override fun TextFieldBuffer.transformInput() {
        val now = asCharSequence().toString()
        if ('\n' in now) {
            val kept = now.replace("\n", "")
            replace(0, length, kept)
            selection = TextRange(kept.length)
            editor.setTitle(kept)
            onTitle(kept)
            page.enterFromTitle()
            return
        }
        if (now != originalText.toString()) {
            editor.setTitle(now)
            onTitle(now)
        }
    }
}

/** The heading of a diary's day: its written date, in the title style. */
@Composable
private fun DayHeading(label: String, type: PageType) {
    Text(label, style = type.title, modifier = Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 8.dp, bottom = 6.dp).testTag("note-day"))
}

/** The page's first line: its title, in the title style. */
@Composable
private fun TitleField(state: TextFieldState, editor: NoteEditorInterface, page: PageModel, type: PageType, focus: FocusRequester, onTitle: (String) -> Unit, onPaste: (Clip, Boolean) -> Unit, onFocus: () -> Unit) {
    val input = remember(editor) { TitleInput(editor, page, onTitle) }
    val paste = Modifier.pasteInNote(LocalContext.current, stringResource(R.string.paste_plain), onPaste)
    Box(Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 8.dp, bottom = 6.dp)) {
        if (state.text.isEmpty()) Text(stringResource(R.string.title), style = type.title.copy(color = type.muted))
        BasicTextField(
            state = state,
            modifier = Modifier.fillMaxWidth().focusRequester(focus).onFocusChanged { if (it.isFocused) onFocus() }
                .then(if (page.canEdit) paste else Modifier).testTag("note-title"),
            readOnly = !page.canEdit,
            inputTransformation = input,
            textStyle = type.title,
            lineLimits = TextFieldLineLimits.MultiLine(),
            keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
            cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
        )
    }
}

/** What adding a file gave: the line to put in, or why not. */
private sealed interface Added {
    data class Line(val line: com.danvics.hearth.notes.Line) : Added
    /** The core has it, to be sent to the page ([number]). */
    data class Kept(val number: Long, val name: String, val image: Boolean) : Added
    /** Hearth is out of reach: the core puts the line in itself later. */
    data object Waits : Added
    data class Failed(val words: String) : Added
}

/** Copies [uri] to the device's cache and has the core keep it for the
 *  page; a picture becomes a picture line, anything else a file line. */
private fun keepFile(context: Context, notes: NotesModel, editor: NoteEditorInterface, uri: Uri): Added {
    val resolver = context.contentResolver
    val unread = Added.Failed(context.getString(R.string.copilot_attach_unreadable))
    val dir = File(context.cacheDir, "notes-add").apply { mkdirs() }
    var local: File? = null
    return try {
        val name = (if (uri.scheme == "file") uri.lastPathSegment else null) ?: resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
            if (c.moveToFirst()) c.getString(0) else null
        } ?: "file"
        val mime = resolver.getType(uri) ?: android.webkit.MimeTypeMap.getSingleton().getMimeTypeFromExtension(name.substringAfterLast('.', "").lowercase()).orEmpty()
        val copy = File(dir, "${System.nanoTime()}-${name.replace('/', '_')}").also { local = it }
        (resolver.openInputStream(uri) ?: return unread).use { input -> copy.outputStream().use { input.copyTo(it) } }
        val image = mime.startsWith("image/")
        Added.Kept(notes.core.notesKeepFile(editor.id(), copy.path, name, image), name, image)
    } catch (e: CoreException) {
        Added.Failed(e.words())
    } catch (_: java.io.IOException) {
        unread
    } catch (_: SecurityException) {
        // The app it came from took the permission to read it back.
        unread
    } finally {
        local?.delete()
    }
}

/** Sends a kept file to its page: the line to put in, or that it waits. */
private suspend fun sendFile(notes: NotesModel, file: Added.Kept): Added = try {
    val src = notes.core.notesAddFile(file.number)
    if (src == null) Added.Waits
    else Added.Line(Line(0, if (file.image) NoteLineKind.IMAGE else NoteLineKind.ATTACHMENT, src = src, name = file.name))
} catch (e: CoreException) {
    Added.Failed(e.words())
}
