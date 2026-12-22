package com.danvics.hearth.pdf

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconToggleButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import com.danvics.hearth.R
import com.danvics.hearth.app.coreCall
import com.danvics.hearth.core.BookPlace
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.PdfLinkGo
import com.danvics.hearth.core.PdfPoint
import com.danvics.hearth.core.PdfRect
import com.danvics.hearth.core.SignWith
import com.danvics.hearth.links.LeaveAsk
import com.danvics.hearth.links.OnLeaveAsked
import com.danvics.hearth.ui.tagsAsIds
import com.danvics.hearth.ui.EmptyState
import com.danvics.hearth.ui.HearthTopBar
import kotlin.math.roundToInt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** What the screen's foot shows. */
private enum class Foot { None, Annotate, Search, Sign }

/**
 * The PDF screen: the pages (PdfPages, drawn by PdfRenderer), and the
 * web PDF editor's work on them, natively: search with hits listed as
 * found, the pages and the contents, a page number to go to, the
 * annotate bar (pen, highlighter, text, shapes, eraser, undo and redo),
 * filling the form field by field, and signing. It saves through the
 * core when it closes and when the app goes to the background.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PdfScreen(model: PdfModel, core: HearthInterface, ask: LeaveAsk, onClose: () -> Unit, onWeb: (next: String) -> Unit) {
    val scope = rememberCoroutineScope()
    val reader = remember { PdfReaderState() }
    val context = LocalContext.current
    val bitmaps = remember(model) { PageBitmaps(pictureLimit(context), model::annotatedPage) }
    val wet = remember { Wet() }
    val snackbar = remember { SnackbarHostState() }
    val sign = remember { SignState().also { it.load(context) } }
    // The model survives a turn of the phone. A tool still in hand must
    // have its bar, especially the one that deletes on a tap.
    var foot by remember(model) {
        mutableStateOf(if (model.tool == Tool.Read || model.tool == Tool.Fill) Foot.None else Foot.Annotate)
    }
    var sheet by remember { mutableStateOf<String?>(null) }
    // The pages a link inside the PDF (or a Contents entry) moved from,
    // the last on top: Back returns there, as Preview's and Acrobat's do.
    val jumps = remember { mutableStateListOf<Int>() }
    val uris = LocalUriHandler.current
    val jump: (Int, Double?) -> Unit = { page, top ->
        if (jumps.size >= 50) jumps.removeAt(0)
        jumps.add(reader.visiblePage)
        scope.launch { reader.goTo(page, top) }
    }
    val follow: (PdfLinkGo) -> Unit = { go ->
        when (go) {
            is PdfLinkGo.Page -> jump(go.page.toInt(), go.top)
            // The core lists only the web and mail; the system opens them.
            is PdfLinkGo.Web -> runCatching { uris.openUri(go.url) }
        }
    }
    var textAt by remember { mutableStateOf<Pair<Int, PdfPoint>?>(null) }
    var closing by remember { mutableStateOf(false) }
    val signedWords = stringResource(R.string.pdf_signed)
    val signedLevel = stringResource(R.string.pdf_signed_level)

    // Exactly one bar owns the page. Finish any text draft before Sign,
    // and leave no drawing tool taking taps once its bar has gone.
    val selectFoot: (Foot) -> Unit = { next ->
        if (foot == Foot.Search) model.search("")
        if (foot == Foot.Sign) sign.place = null
        model.useTool(if (next == Foot.Annotate) Tool.Pen else Tool.Read)
        foot = next
    }
    LaunchedEffect(foot, sign.signature) {
        if (foot != Foot.Sign) return@LaunchedEffect
        sign.certificates = runCatching { coreCall { core.signCertificates() } }.getOrNull()
        sign.with = sign.certificates?.preferred ?: SignWith.PICTURE
        placeFirst(sign, model, reader)
    }
    LaunchedEffect(model.field) {
        if (model.field != null && foot == Foot.Search) {
            model.search("")
            foot = Foot.None
        }
    }

    DisposableEffect(bitmaps) { onDispose { bitmaps.close() } }
    // Memory given back when Android asks (running low, or the app hidden):
    // the pictures drawn ahead can be a few hundred MB on a tablet, so
    // only the page in view stays.
    DisposableEffect(context, bitmaps) {
        val trim = object : android.content.ComponentCallbacks2 {
            override fun onTrimMemory(level: Int) {
                @Suppress("DEPRECATION")
                if (level >= android.content.ComponentCallbacks2.TRIM_MEMORY_RUNNING_LOW) bitmaps.trimTo(reader.visiblePage)
            }
            override fun onConfigurationChanged(newConfig: android.content.res.Configuration) = Unit
            @Deprecated("Deprecated in Java")
            override fun onLowMemory() = bitmaps.trimTo(reader.visiblePage)
        }
        context.registerComponentCallbacks(trim)
        onDispose { context.unregisterComponentCallbacks(trim) }
    }
    // The app going to the background saves (the screen may never come back).
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) { scope.launch { model.save() } }
    // Opened to read: at Hearth's reading place (the web's reader keeps
    // the same), and the page in view saved as that place as one reads,
    // sent to Hearth when the screen goes.
    if (model.reading) {
        var placed by remember(model) { mutableStateOf(false) }
        LaunchedEffect(model, model.sizes.size) {
            if (placed || model.sizes.isEmpty()) return@LaunchedEffect
            placed = true
            val book = runCatching { withContext(Dispatchers.IO) { core.readerOpen(model.entry.id) } }.getOrNull()
            val p = book?.place as? BookPlace.Pdf ?: return@LaunchedEffect
            val page = (p.page - 1).toInt()
            if (page in model.sizes.indices) reader.goTo(page, if (p.at > 0) p.at * model.sizes[page].height else null)
        }
        LaunchedEffect(model) {
            snapshotFlow { reader.visiblePage }.drop(1).collect { page ->
                if (placed) runCatching { core.readerSavePdfPlace(model.entry.id, page + 1L, 0.0, model.sizes.size.toLong()) }
            }
        }
        DisposableEffect(model) {
            onDispose {
                @OptIn(kotlinx.coroutines.DelicateCoroutinesApi::class)
                kotlinx.coroutines.GlobalScope.launch(Dispatchers.IO) { runCatching { core.readerSendPlaces() } }
            }
        }
    }
    fun finish(web: Boolean = false) {
        if (closing || sign.busy) return
        closing = true
        scope.launch {
            try {
                if (model.saveForClose(web) == PdfModel.Close.Saved) {
                    if (web) onWeb("/pdf/${model.entry.id}") else onClose()
                }
            } finally {
                closing = false
            }
        }
    }
    val close: () -> Unit = { finish() }
    // A link waiting closes this as Back does. Words being typed for a
    // text box, or a signature being drawn, are finished first.
    OnLeaveAsked(ask, ready = !closing && !sign.busy && textAt == null && sheet != "signature", leave = close)
    BackHandler {
        when {
            closing || sign.busy -> Unit
            model.field != null -> model.goToField(null)
            foot != Foot.None -> selectFoot(Foot.None)
            else -> close()
        }
    }
    model.notice?.let { n -> LaunchedEffect(n) { snackbar.showSnackbar(n); model.notice = null } }

    Scaffold(
        topBar = {
            if (foot == Foot.Search) SearchBar(model, onBack = { selectFoot(Foot.None) })
            else HearthTopBar(model.entry.name, onBack = close, backTag = "pdf-back") { TopActions(model, foot, selectFoot, { sheet = it }) }
        },
        snackbarHost = { SnackbarHost(snackbar) },
        modifier = Modifier.testTag("pdf-screen"),
    ) { padding ->
        // Above the keyboard: the form bar's field is typed into with it up.
        Column(Modifier.padding(padding).consumeWindowInsets(padding).imePadding().fillMaxSize()) {
            Box(Modifier.weight(1f)) {
                when (val p = model.phase) {
                    PdfModel.Phase.Opening -> CircularProgressIndicator(Modifier.align(Alignment.Center))
                    is PdfModel.Phase.Failed -> EmptyState(R.drawable.ic_file_pdf, p.words)
                    is PdfModel.Phase.Password -> PasswordDialog(p.wrong, onOpen = { model.open(it) }, onDismiss = close)
                    PdfModel.Phase.Ready -> {
                        val accent = MaterialTheme.colorScheme.primary
                        PdfPages(
                            model.shown, model.version, model.sizes, bitmaps, reader,
                            pageInput = { page, scale ->
                                if (foot == Foot.Sign) signInput(page, scale) { pg, at -> scope.launch { placeSignature(sign, model, pg, at) } }
                                else pageTools(model, wet, page, scale, scope, { pg, at -> textAt = pg to at }, follow)
                            },
                        ) { page, scale ->
                            PageMarks(model, wet, page, scale, accent)
                            if (foot == Foot.Sign) SignBox(sign, page, scale)
                        }
                        PageChip(reader.visiblePage, model.sizes.size, Modifier.align(Alignment.BottomStart)) { sheet = "jump" }
                        if (jumps.isNotEmpty()) {
                            val to = jumps.last()
                            BackChip(to, Modifier.align(Alignment.TopStart)) {
                                jumps.removeAt(jumps.size - 1)
                                scope.launch { reader.goTo(to) }
                            }
                        }
                    }
                }
            }
            val field = model.field
            when {
                field != null -> FormBar(model, field) { f ->
                    f.widgets.firstOrNull()?.let { w -> scope.launch { reader.goTo(w.page.toInt(), (w.rect.y0 - 80).coerceAtLeast(0.0)) } }
                }
                foot == Foot.Annotate -> AnnotateBar(model) { selectFoot(Foot.None) }
                foot == Foot.Search -> HitsPanel(model.hits, model.searching, model.hit) { h ->
                    model.hit = h
                    scope.launch { reader.goTo(h.page.toInt(), (h.quads.firstOrNull()?.topLeft?.y ?: 0.0) - 80) }
                }
                foot == Foot.Sign -> SignBar(sign, onSign = {
                    val place = sign.place ?: return@SignBar
                    val mark = sign.signature ?: return@SignBar
                    sign.busy = true
                    scope.launch {
                        val level = model.sign(place, mark, sign.with, sign.nameDate)
                        sign.busy = false
                        if (level != null) {
                            selectFoot(Foot.None)
                            snackbar.showSnackbar(if (level == "picture") signedWords else signedLevel.format(level))
                        }
                    }
                }, onCancel = { selectFoot(Foot.None) })
            }
        }
    }

    when (sheet) {
        "pages" -> PagesSheet(model.shown, model.version, model.sizes, bitmaps, reader.visiblePage, onPick = { p ->
            sheet = null
            scope.launch { reader.goTo(p) }
        }, onDismiss = { sheet = null })
        "outline" -> {
            val tree = remember(model.outline) { OutlineTree(model.outline.map { it.title }, model.outline.map { it.depth.toInt() }, model.outline.map { it.page?.toInt() }) }
            OutlineSheet(tree, tree.current(reader.visiblePage), onPick = { i ->
                sheet = null
                val e = model.outline[i]
                e.page?.let { p -> jump(p.toInt(), e.top) }
            }, onDismiss = { sheet = null })
        }
        "jump" -> PageJumpDialog(model.sizes.size, onGo = { p ->
            sheet = null
            scope.launch { reader.goTo(p) }
        }, onDismiss = { sheet = null })
        "signature" -> SignatureSheet(core, onChosen = { id ->
            sheet = null
            sign.signature = id
            selectFoot(Foot.Sign)
        }, onDismiss = { sheet = null })
    }
    textAt?.let { (page, at) ->
        TextBoxDialog(onPlace = { text ->
            textAt = null
            val lines = text.lines().size
            model.textBox(page, PdfRect(at.x, at.y, at.x + TEXT_BOX_WIDTH, at.y + lines * TEXT_LINE + 8), text)
        }, onDismiss = { textAt = null })
    }
    model.closeFailure?.let { failure ->
        AlertDialog(
            onDismissRequest = { model.answerClose(failure) },
            title = { Text(stringResource(R.string.pdf_save_failed)) },
            text = { Text(stringResource(R.string.pdf_discard_warning, failure.words)) },
            confirmButton = {
                TextButton(onClick = {
                    if (model.answerClose(failure)) finish(failure.web)
                }, modifier = Modifier.testTag("pdf-close-retry")) { Text(stringResource(R.string.retry)) }
            },
            dismissButton = {
                Column {
                    TextButton(onClick = {
                        if (model.answerClose(failure)) onClose()
                    }, modifier = Modifier.testTag("pdf-close-discard")) {
                        Text(stringResource(R.string.discard), color = MaterialTheme.colorScheme.error)
                    }
                    TextButton(onClick = { model.answerClose(failure) }, modifier = Modifier.testTag("pdf-close-cancel")) {
                        Text(stringResource(com.danvics.hearth.shared.R.string.cancel))
                    }
                }
            },
        )
    }
    if (model.needsWeb) {
        AlertDialog(
            onDismissRequest = { model.needsWeb = false },
            title = { Text(stringResource(R.string.pdf_needs_scripts)) },
            confirmButton = {
                TextButton(onClick = {
                    model.needsWeb = false
                    finish(web = true)
                }, modifier = Modifier.testTag("pdf-open-web")) { Text(stringResource(R.string.pdf_open_web)) }
            },
            dismissButton = { TextButton(onClick = { model.needsWeb = false }) { Text(stringResource(com.danvics.hearth.shared.R.string.cancel)) } },
        )
    }
    if (model.askSignatures) {
        AlertDialog(
            onDismissRequest = model::declineSignatures,
            title = { Text(stringResource(R.string.pdf_signed_title)) },
            confirmButton = { TextButton(onClick = model::agreeSignaturesMayBreak, modifier = Modifier.testTag("pdf-signed-change")) { Text(stringResource(R.string.pdf_signed_change)) } },
            dismissButton = { TextButton(onClick = model::declineSignatures) { Text(stringResource(com.danvics.hearth.shared.R.string.cancel)) } },
        )
    }
}

/** A new text box's width and its line height, in points (12 pt text). */
private const val TEXT_BOX_WIDTH = 180.0
private const val TEXT_LINE = 16.0

/** The bar's actions: contents (when the PDF has them), search, pages,
 *  and (when the file may change) annotate, fill in and sign. */
@Composable
private fun TopActions(model: PdfModel, foot: Foot, setFoot: (Foot) -> Unit, setSheet: (String) -> Unit) {
    if (model.phase != PdfModel.Phase.Ready) return
    // Contents, in the bar itself when the PDF has one (Maintainer,
    // 2026-12-09: in More nobody found it).
    if (model.outline.isNotEmpty()) {
        IconButton(onClick = { setSheet("outline") }, modifier = Modifier.testTag("pdf-outline")) {
            Icon(painterResource(R.drawable.ic_pdf_outline), stringResource(R.string.pdf_outline))
        }
    }
    IconButton(onClick = { setFoot(Foot.Search) }, modifier = Modifier.testTag("pdf-search")) {
        Icon(painterResource(R.drawable.ic_search), stringResource(R.string.search))
    }
    // Opened to read: the tools wait behind Edit.
    if (model.mayEdit && !model.editable) {
        TextButton(onClick = { model.editing = true }, modifier = Modifier.testTag("pdf-edit")) { Text(stringResource(R.string.pdf_edit)) }
    }
    if (model.editable) {
        IconToggleButton(checked = foot == Foot.Annotate, onCheckedChange = { on ->
            setFoot(if (on) Foot.Annotate else Foot.None)
        }, modifier = Modifier.testTag("pdf-annotate")) {
            Icon(painterResource(R.drawable.ic_pen), stringResource(R.string.pdf_annotate))
        }
    }
    var more by remember { mutableStateOf(false) }
    IconButton(onClick = { more = true }, modifier = Modifier.testTag("pdf-more")) {
        Icon(painterResource(R.drawable.ic_more), null)
    }
    val reading = com.danvics.hearth.library.LocalReading.current
    DropdownMenu(more, { more = false }, Modifier.tagsAsIds()) {
        // Read, as the web's PDF screen has it: the PDF joins the Library.
        // Filled and off once it is there.
        if (reading != null) {
            val held = reading.held(model.entry.id)
            DropdownMenuItem(text = { Text(stringResource(R.string.read)) },
                leadingIcon = { Icon(painterResource(if (held) R.drawable.ic_app_library_on else R.drawable.ic_app_library), null) },
                enabled = !held,
                onClick = { more = false; reading.add(model.entry) }, modifier = Modifier.testTag("pdf-menu-read"))
        }
        DropdownMenuItem(text = { Text(stringResource(R.string.pdf_pages)) }, leadingIcon = { Icon(painterResource(R.drawable.ic_pdf_pages), null) },
            onClick = { more = false; setSheet("pages") }, modifier = Modifier.testTag("pdf-menu-pages"))
        DropdownMenuItem(text = { Text(stringResource(R.string.pdf_go_to_page)) }, leadingIcon = { Icon(painterResource(R.drawable.ic_pdf_page_number), null) },
            onClick = { more = false; setSheet("jump") }, modifier = Modifier.testTag("pdf-menu-jump"))
        if (model.editable && model.fieldOrder.isNotEmpty()) {
            DropdownMenuItem(text = { Text(stringResource(R.string.pdf_fill)) }, leadingIcon = { Icon(painterResource(R.drawable.ic_pdf_form), null) },
                onClick = { more = false; setFoot(Foot.None); model.goToField(0) }, modifier = Modifier.testTag("pdf-menu-fill"))
        }
        if (model.editable) {
            DropdownMenuItem(text = { Text(stringResource(R.string.pdf_sign)) }, leadingIcon = { Icon(painterResource(R.drawable.ic_signature), null) },
                onClick = { more = false; setFoot(Foot.None); setSheet("signature") }, modifier = Modifier.testTag("pdf-menu-sign"))
        }
    }
}

/** The bar's search field; the hits list below the pages. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SearchBar(model: PdfModel, onBack: () -> Unit) {
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    TopAppBar(
        navigationIcon = {
            IconButton(onClick = onBack, modifier = Modifier.testTag("pdf-search-close")) {
                Icon(painterResource(R.drawable.ic_arrow_back), stringResource(com.danvics.hearth.shared.R.string.back))
            }
        },
        title = {
            TextField(
                value = model.query,
                onValueChange = { model.search(it) },
                singleLine = true,
                placeholder = { Text(stringResource(R.string.search)) },
                colors = TextFieldDefaults.colors(focusedContainerColor = Color.Transparent, unfocusedContainerColor = Color.Transparent),
                modifier = Modifier.fillMaxWidth().focusRequester(focus).testTag("pdf-search-field"),
            )
        },
        colors = TopAppBarDefaults.topAppBarColors(containerColor = MaterialTheme.colorScheme.background),
    )
}

/** Back to page [page] (from 0) after a link or a Contents entry. */
@Composable
private fun BackChip(page: Int, modifier: Modifier, onClick: () -> Unit) {
    val words = stringResource(R.string.pdf_back_to_page, page + 1)
    Surface(
        shape = RoundedCornerShape(50),
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
        shadowElevation = 3.dp,
        modifier = modifier.padding(12.dp).heightIn(min = 48.dp).clickable(onClickLabel = words, onClick = onClick)
            .semantics { contentDescription = words }.testTag("pdf-link-back"),
    ) {
        Row(Modifier.padding(horizontal = 12.dp, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(painterResource(R.drawable.ic_chevron_left), null, Modifier.size(18.dp))
            Text(stringResource(com.danvics.hearth.shared.R.string.back), Modifier.padding(start = 4.dp), style = MaterialTheme.typography.labelLarge)
        }
    }
}

/** The page in view, "3 of 12"; a tap asks for a page to go to. Dark
 *  in both themes: it sits on the paper, which is white in both (the
 *  dark theme's inverse surface is light and vanished on it). */
@Composable
private fun PageChip(page: Int, count: Int, modifier: Modifier, onClick: () -> Unit) {
    Surface(
        shape = RoundedCornerShape(50),
        color = Color.Black.copy(alpha = 0.72f),
        modifier = modifier.padding(12.dp).clickable(onClick = onClick).testTag("pdf-page-chip"),
    ) {
        Text(stringResource(R.string.pdf_page_of, page + 1, count), color = Color.White,
            style = MaterialTheme.typography.labelLarge, modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp))
    }
}

/**
 * The annotate bar: the tools (pen, highlighter, text, the four shapes,
 * eraser), the colour of the one in hand, undo and redo, and Done.
 */
@Composable
private fun AnnotateBar(model: PdfModel, onDone: () -> Unit) {
    Surface(tonalElevation = 3.dp, modifier = Modifier.fillMaxWidth().navigationBarsPadding().testTag("pdf-annotate-bar")) {
        Column(Modifier.padding(vertical = 4.dp)) {
            Row(Modifier.padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Row(Modifier.weight(1f, fill = false).horizontalScroll(rememberScrollState())) {
                    ToolButton(model, Tool.Pen, R.drawable.ic_pen, R.string.pdf_pen)
                    ToolButton(model, Tool.Highlighter, R.drawable.ic_highlighter, R.string.pdf_highlighter)
                    ToolButton(model, Tool.Text, R.drawable.ic_pdf_textbox, R.string.pdf_text)
                    MarkMenu(model)
                    ToolButton(model, Tool.Rectangle, R.drawable.ic_pdf_rectangle, R.string.pdf_rectangle)
                    ToolButton(model, Tool.Oval, R.drawable.ic_pdf_oval, R.string.pdf_oval)
                    ToolButton(model, Tool.Line, R.drawable.ic_pdf_line, R.string.pdf_line)
                    ToolButton(model, Tool.Arrow, R.drawable.ic_pdf_arrow, R.string.pdf_arrow)
                }
                // Keep Delete visible even when the last shapes scroll away.
                ToolButton(model, Tool.Eraser, R.drawable.ic_delete, R.string.pdf_eraser)
            }
            // The colours, then undo, redo and Done, always in view.
            Row(Modifier.padding(end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Row(Modifier.weight(1f).horizontalScroll(rememberScrollState())) {
                    if (model.tool != Tool.Eraser && model.tool.mark == null) Swatches(model)
                }
                IconButton(onClick = model::undo, enabled = model.canUndo, modifier = Modifier.testTag("pdf-undo")) {
                    Icon(painterResource(R.drawable.ic_undo), stringResource(R.string.undo))
                }
                IconButton(onClick = model::redo, enabled = model.canRedo, modifier = Modifier.testTag("pdf-redo")) {
                    Icon(painterResource(R.drawable.ic_redo), stringResource(R.string.redo))
                }
                TextButton(onClick = onDone, modifier = Modifier.testTag("pdf-annotate-done")) { Text(stringResource(R.string.done)) }
            }
        }
    }
}

/** A tool's icon, including its selected state and accessible name. */
@Composable
private fun ToolButton(model: PdfModel, tool: Tool, icon: Int, label: Int) {
    IconToggleButton(checked = model.tool == tool, onCheckedChange = { model.useTool(tool) },
        modifier = Modifier.testTag("pdf-tool-${tool.name.lowercase()}")) {
        Icon(painterResource(icon), stringResource(label))
    }
}

/** One place for printed boxes. Show the chosen shape as a preview. */
@Composable
private fun MarkMenu(model: PdfModel) {
    var expanded by remember { mutableStateOf(false) }
    val labels = mapOf(Tool.Tick to R.string.pdf_add_tick, Tool.Cross to R.string.pdf_add_cross, Tool.Dot to R.string.pdf_add_dot)
    val selected = model.tool.takeIf { it.mark != null }
    Box {
        IconToggleButton(checked = selected != null, onCheckedChange = { expanded = true }, modifier = Modifier.testTag("pdf-marks")) {
            val label = stringResource(selected?.let { labels.getValue(it) } ?: R.string.pdf_marks)
            Box(Modifier.semantics { contentDescription = label }) { MarkIcon(selected ?: Tool.Tick) }
        }
        DropdownMenu(expanded, { expanded = false }, Modifier.tagsAsIds()) {
            for ((tool, label) in labels) {
                DropdownMenuItem(text = { Text(stringResource(label)) }, leadingIcon = { MarkIcon(tool) },
                    onClick = { expanded = false; model.useTool(tool) },
                    modifier = Modifier.testTag("pdf-tool-${tool.name.lowercase()}"))
            }
        }
    }
}

/** A dot is the ink itself, just as on the page. */
@Composable
private fun MarkIcon(tool: Tool) {
    if (tool == Tool.Dot) Box(Modifier.size(12.dp).background(androidx.compose.material3.LocalContentColor.current, CircleShape))
    else Icon(painterResource(if (tool == Tool.Cross) R.drawable.ic_close else R.drawable.ic_check), null)
}

/** The colours of the tool in hand (the highlighter keeps its own). */
@Composable
private fun Swatches(model: PdfModel) {
    val marker = model.tool == Tool.Highlighter
    val chosen = if (marker) model.marker else model.ink
    Row(Modifier.padding(horizontal = 16.dp, vertical = 4.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        for (c in InkColour.entries) {
            val on = c == chosen
            Box(
                Modifier
                    .size(28.dp)
                    .background(c.color(), CircleShape)
                    .border(if (on) 3.dp else 1.dp, if (on) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outlineVariant, CircleShape)
                    .clickable { if (marker) model.marker = c else model.ink = c }
                    .semantics { contentDescription = c.name }
                    .testTag("pdf-colour-${c.name.lowercase()}"),
            )
        }
    }
}

/** While placing a signature: a press on a page, in its view space. */
private fun Modifier.signInput(page: Int, scale: Float, onTap: (Int, PdfPoint) -> Unit): Modifier =
    pointerInput("sign", page, scale) {
        detectTapGestures { at -> onTap(page, PdfPoint((at.x / scale).toDouble(), (at.y / scale).toDouble())) }
    }

/**
 * A press while signing: on or near one of the form's signature fields the
 * signature goes into that field, elsewhere it is drawn on the page there;
 * what the PDF's own settings refuse (a form locked against changes takes
 * signatures in its fields only) is said now, and the place stays.
 */
private suspend fun placeSignature(sign: SignState, model: PdfModel, page: Int, at: PdfPoint) {
    val s = model.sizes.getOrNull(page) ?: return
    val field = model.signatureField(page, at)
    model.signRefusal(field != null, sign.with)?.let {
        model.notice = it
        return
    }
    if (field != null) sign.placeIn(field) else sign.placeAt(page, at.x, at.y, s.width, s.height)
}

/** Where the signature starts once chosen: the form's first signature
 *  field (shown), else the lower middle of the page in view when the PDF
 *  may be drawn on; else nowhere until a press. */
private suspend fun placeFirst(sign: SignState, model: PdfModel, reader: PdfReaderState) {
    model.firstSignatureField()?.let { f ->
        sign.placeIn(f)
        // The field low in view, the form above it.
        reader.goTo(f.page.toInt(), (f.rect.y0 - 240).coerceAtLeast(0.0))
        return
    }
    val page = reader.visiblePage
    val s = model.sizes.getOrNull(page) ?: return
    if (model.signRefusal(false, sign.with) == null) sign.placeAt(page, s.width / 2, s.height * 0.75, s.width, s.height)
}

/** The signature's box on its page. */
@Composable
private fun androidx.compose.foundation.layout.BoxScope.SignBox(sign: SignState, page: Int, scale: Float) {
    val p = sign.place?.takeIf { it.page.toInt() == page } ?: return
    val density = LocalDensity.current
    with(density) {
        Box(
            Modifier
                .offset { IntOffset((p.x * scale).roundToInt(), (p.y * scale).roundToInt()) }
                .size((p.width * scale).toFloat().toDp(), (p.height * scale).toFloat().toDp())
                .border(2.dp, MaterialTheme.colorScheme.primary, RoundedCornerShape(4.dp))
                .background(MaterialTheme.colorScheme.primary.copy(alpha = 0.08f))
                .testTag("pdf-sign-box"),
        ) {
            Text(stringResource(R.string.pdf_signature), color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.labelMedium,
                maxLines = 1, overflow = TextOverflow.Clip, modifier = Modifier.align(Alignment.Center))
        }
    }
}

/** The most the page pictures may hold: an eighth of the device's memory,
 *  none beyond the base size on a device Android calls low on memory. */
private fun pictureLimit(context: android.content.Context): Long {
    val am = context.getSystemService(android.app.ActivityManager::class.java) ?: return 0
    if (am.isLowRamDevice) return 0
    val info = android.app.ActivityManager.MemoryInfo().also(am::getMemoryInfo)
    return info.totalMem / 8
}
