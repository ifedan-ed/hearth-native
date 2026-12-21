package com.danvics.hearth.pdf

import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.danvics.hearth.app.coreCall
import com.danvics.hearth.app.words
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.FileEntry
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.PdfColor
import com.danvics.hearth.core.PdfCommentStyle
import com.danvics.hearth.core.PdfDocument
import com.danvics.hearth.core.PdfException
import com.danvics.hearth.core.PdfFieldInput
import com.danvics.hearth.core.PdfFieldKind
import com.danvics.hearth.core.PdfFieldValue
import com.danvics.hearth.core.PdfLink
import com.danvics.hearth.core.PdfLinkGo
import com.danvics.hearth.core.PdfFormField
import com.danvics.hearth.core.PdfFormMark
import com.danvics.hearth.core.PdfGlyphRange
import com.danvics.hearth.core.PdfHit
import com.danvics.hearth.core.PdfMarkup
import com.danvics.hearth.core.PdfOutlineEntry
import com.danvics.hearth.core.PdfPageSize
import com.danvics.hearth.core.PdfPoint
import com.danvics.hearth.core.PdfQuad
import com.danvics.hearth.core.PdfRect
import com.danvics.hearth.core.PdfSearchOptions
import com.danvics.hearth.core.PdfSearchSink
import com.danvics.hearth.core.PdfShape
import com.danvics.hearth.core.PdfSignatureField
import com.danvics.hearth.core.SignPlace
import com.danvics.hearth.core.SignWith
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.joinAll
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.util.concurrent.atomic.AtomicBoolean

/**
 * One open PDF on the PDF screen, as the web's PDF editor works it
 * (web/src/screens/pdf): read it, annotate it, fill its form, sign it.
 *
 * Every change to the file is the core's engine (the core's PdfDocument:
 * the same steps Hearth's server runs for the web, so the bytes match),
 * made on the document in memory; the pages are drawn by Android's
 * PdfRenderer from a copy the core writes after each change
 * ([shownFile]), so what is drawn is what will be saved. Nothing reaches
 * the file until [save] (the screen calls it when it closes or the app
 * goes to the background): the core's copy is written, then sent with the
 * core's conditional upload (`saveEdit`), which replaces only the version
 * the edits started from, so a change made elsewhere meanwhile is a
 * conflict for the person to settle in Transfers, never overwritten.
 *
 * Calls into the document run on one worker thread, in order; the state
 * the screen draws is Compose state, set on the main thread.
 */
class PdfModel(
    private val core: HearthInterface,
    val entry: FileEntry,
    /** The app's cache folder: where the shown copy is written. */
    private val cacheDir: File,
    /** Starts the transfers after an upload was queued (WorkManager). */
    private val sendQueued: () -> Unit,
    private val scope: CoroutineScope,
) {
    /** Where the screen stands. */
    sealed interface Phase {
        data object Opening : Phase
        /** The file asks for a password (again, when [wrong]). */
        data class Password(val wrong: Boolean) : Phase
        data object Ready : Phase
        /** It cannot be opened; [words] say why. */
        data class Failed(val words: String) : Phase
    }

    var phase by mutableStateOf<Phase>(Phase.Opening)
        private set

    /** Every page's size as shown, in points (the core's). */
    var sizes by mutableStateOf<List<PdfPageSize>>(emptyList())
        private set

    /** The file the pages are drawn from, and its version: bumped after
     *  every change so the pages are drawn again. */
    var shown by mutableStateOf<File?>(null)
        private set
    var version by mutableIntStateOf(0)
        private set

    var outline by mutableStateOf<List<PdfOutlineEntry>>(emptyList())
        private set
    /** Each page's links a tap follows (a place in the file, the web or
     *  mail), read once at open. */
    private var links: List<List<PdfLink>> = emptyList()
    var fields by mutableStateOf<List<PdfFormField>>(emptyList())
        private set
    var canUndo by mutableStateOf(false)
        private set
    var canRedo by mutableStateOf(false)
        private set

    /** The file may be changed: the person may edit it on Hearth, and it
     *  is no XFA form. */
    var mayEdit by mutableStateOf(false)
        private set

    /** Opened from the Library to read (Maintainer, 2026-12-07: as the web's
     *  Library opens its reader): the editing tools wait behind Edit, and
     *  the place is Hearth's reading place, kept as one reads. */
    var reading by mutableStateOf(false)

    /** Edit was chosen on a PDF opened to read: its tools are offered. */
    var editing by mutableStateOf(false)

    /** Whether the editing tools are offered: the file may change, and it
     *  was not opened to read or Edit was chosen. */
    val editable: Boolean get() = mayEdit && (!reading || editing)

    /** A signed PDF whose change waits for the person's agreement. */
    var askSignatures by mutableStateOf(false)
        private set

    /** A short line to show (a refusal, a failure); cleared when shown. */
    var notice by mutableStateOf<String?>(null)

    /** The form needs its scripts: it is filled on the web (the screen
     *  offers Hearth's PDF page); cleared when answered. */
    var needsWeb by mutableStateOf(false)

    /** The tool in hand; Read when none. */
    var tool by mutableStateOf(Tool.Read)
        private set

    /** The colour of the pen, shapes and text boxes, and the highlighter's. */
    var ink by mutableStateOf(InkColour.Black)
    var marker by mutableStateOf(InkColour.Yellow)

    /** The search: its words, its hits as found, whether it runs. */
    var query by mutableStateOf("")
    val hits = mutableStateListOf<PdfHit>()
    var searching by mutableStateOf(false)
        private set
    /** The hit shown on the page. */
    var hit by mutableStateOf<PdfHit?>(null)

    /** The form field being filled (its place in [fieldOrder]). */
    var field by mutableStateOf<Int?>(null)
        private set

    /** A text field's draft belongs to the document. Closing or signing
     *  can start the save before Compose disposes of the field. */
    var fieldText by mutableStateOf("")
        private set
    private var originalText = ""

    // Both the edit worker and the page renderer read this reference.
    // PdfDocument serialises access to its engine internally.
    @Volatile private var doc: PdfDocument? = null
    private var local: String? = null
    // A background save may still be queued when the person signs.
    @Volatile private var lastUpload: Long? = null
    // Only the serial worker touches this. saveTo marks the copy clean
    // before saveEdit can fail, so a retry must still queue those bytes.
    private var needsUpload = false
    private var editCount = 0
    private var password: String? = null
    private var search: Job? = null
    private var searchStop: AtomicBoolean? = null

    @OptIn(ExperimentalCoroutinesApi::class)
    private val worker = Dispatchers.IO.limitedParallelism(1)

    /** The account's username: who comments are by, as on the web. */
    private val author: String get() = core.account()?.username.orEmpty()

    /** Called on the page renderer's own thread, only on a cache miss. */
    internal fun annotatedPage(page: Int) = doc?.annotatedPageDescriptor(page, cacheDir)

    /** Opens the file: its copy on the device (fetched when there is no
     *  current one), then the document. */
    fun open(password: String? = null) {
        this.password = password
        phase = Phase.Opening
        scope.launch {
            val opened = try {
                withContext(worker) {
                    val copy = local ?: core.openFile(entry.path).local
                    local = copy
                    PdfDocument.open(copy, password)
                }
            } catch (e: PdfException.NeedsPassword) {
                phase = Phase.Password(wrong = false)
                return@launch
            } catch (e: PdfException.WrongPassword) {
                phase = Phase.Password(wrong = true)
                return@launch
            } catch (e: PdfException) {
                phase = Phase.Failed(e.words())
                return@launch
            } catch (e: CoreException) {
                phase = Phase.Failed(e.words())
                return@launch
            }
            show(opened, File(local!!))
        }
    }

    /** The document opened: its pages laid out, drawn from [file]. */
    private suspend fun show(opened: PdfDocument, file: File) {
        val (s, o, f, xfa) = withContext(worker) { Quad(opened.pageSizes(), opened.outline(), opened.formFields(), opened.isXfa()) }
        val l = withContext(worker) { s.indices.map { opened.links(it.toUInt()) } }
        doc?.close()
        doc = opened
        sizes = s
        outline = o
        links = l
        fields = f
        mayEdit = entry.perms.toInt() and 2 != 0 && !xfa
        shown = file
        version++
        refreshHistory()
        phase = Phase.Ready
    }

    private data class Quad<A, B, C, D>(val a: A, val b: B, val c: C, val d: D)

    // ---- Annotate ----------------------------------------------------

    /** Freehand strokes with the pen (view-space points of one page). */
    fun ink(page: Int, strokes: List<List<PdfPoint>>) = edit {
        it.addInk(page.toUInt(), strokes, style(ink, width = PEN_WIDTH), "", author)
    }

    /** A highlight of the glyphs [range] on [page] (the highlighter). */
    fun highlight(page: Int, range: PdfGlyphRange) = edit {
        val quads = it.selectionQuads(page.toUInt(), range)
        if (quads.isNotEmpty()) it.addMarkup(page.toUInt(), PdfMarkup.HIGHLIGHT, quads, style(marker), "", author)
    }

    /** A shape drawn with the shapes tool. */
    fun shape(page: Int, shape: PdfShape) = edit { it.addShape(page.toUInt(), shape, style(ink, width = SHAPE_WIDTH), "", author) }

    /** A printed box, or a checkbox with a real value. */
    fun markBox(page: Int, at: PdfPoint, mark: PdfFormMark) = edit {
        it.markBox(page.toUInt(), at, mark, author)
    }

    /** A text box with [text] in [rect]. */
    fun textBox(page: Int, rect: PdfRect, text: String) = edit {
        it.addTextBox(page.toUInt(), rect, text, null, style(ink), author)
    }

    /** The eraser at [at]: the comment under it goes. */
    fun erase(page: Int, at: PdfPoint) = edit { d ->
        d.commentAt(page.toUInt(), at, ERASER_REACH)?.let { d.deleteComment(it.page, it.index) }
    }

    fun undo() = edit { it.undo() }
    fun redo() = edit { it.redo() }

    // ---- Text --------------------------------------------------------

    /** The glyph at [at] on [page], to start or stretch a selection. */
    suspend fun glyphAt(page: Int, at: PdfPoint): UInt? = withContext(worker) {
        runCatching { doc?.glyphAt(page.toUInt(), at) }.getOrNull()
    }

    /** The quads of glyphs [range] on [page] (a selection's look). */
    suspend fun quads(page: Int, range: PdfGlyphRange): List<PdfQuad> = withContext(worker) {
        runCatching { doc?.selectionQuads(page.toUInt(), range) }.getOrNull().orEmpty()
    }

    /** Searches every page; hits arrive in page order as they are found. */
    fun search(words: String) {
        query = words
        searchStop?.set(true)
        search?.cancel()
        hits.clear()
        hit = null
        val d = doc ?: return
        if (words.isBlank()) {
            searching = false
            return
        }
        val stop = AtomicBoolean(false)
        searchStop = stop
        searching = true
        search = scope.launch {
            val sink = object : PdfSearchSink {
                override fun hit(hit: PdfHit): Boolean {
                    if (stop.get()) return false
                    scope.launch(Dispatchers.Main) { if (!stop.get()) hits.add(hit) }
                    return true
                }

                override fun pageDone(page: UInt): Boolean = !stop.get()
            }
            withContext(Dispatchers.IO) { d.search(words, PdfSearchOptions(caseSensitive = false, wholeWords = false), sink) }
            if (!stop.get()) searching = false
        }
    }

    // ---- Forms -------------------------------------------------------

    /** The fields a person fills, in the form's tab order: those with a
     *  place on a page, neither buttons nor signatures nor read only. */
    val fieldOrder: List<PdfFormField>
        get() = fields.filter { f ->
            f.widgets.isNotEmpty() && !f.readOnly && f.kind != PdfFieldKind.PUSH_BUTTON && f.kind != PdfFieldKind.SIGNATURE
        }

    /** Changing tools ends a field before its bar disappears. */
    fun useTool(next: Tool) {
        if (next != Tool.Fill) goToField(null)
        tool = next
    }

    /** Starts filling at the field [index] of [fieldOrder] (none: ends). */
    fun goToField(index: Int?) {
        val order = fieldOrder
        val next = index?.takeIf { it in order.indices }
        if (next == field) return
        commitFieldText()
        field = next
        tool = if (next == null) Tool.Read else Tool.Fill
        originalText = next?.let { order[it].value.firstOrNull() }.orEmpty()
        fieldText = originalText
    }

    /** Limit characters without cutting a supplementary character in two. */
    fun editFieldText(value: String) {
        val f = field?.let { fieldOrder.getOrNull(it) } ?: return
        if (f.kind != PdfFieldKind.TEXT) return
        val limit = f.maxLen
        fieldText = if (limit != null && value.codePointCount(0, value.length).toUInt() > limit) {
            value.substring(0, value.offsetByCodePoints(0, limit.toInt()))
        } else value
    }

    /** One undo step on leaving the field or saving, including an empty value. */
    private fun commitFieldText() {
        if (fieldText == originalText) return
        val f = field?.let { fieldOrder.getOrNull(it) } ?: return
        if (f.kind != PdfFieldKind.TEXT) return
        fill(f.name, PdfFieldInput.Text(fieldText))
        originalText = fieldText
    }

    /** The field whose widget is at [at] on [page], to fill it. */
    fun fieldAt(page: Int, at: PdfPoint): Int? = fieldOrder.indexOfFirst { f ->
        f.widgets.any { w -> w.page.toInt() == page && at.x in w.rect.x0..w.rect.x1 && at.y in w.rect.y0..w.rect.y1 }
    }.takeIf { it >= 0 }

    /** Where the link under [at] on [page] goes, or null for none. */
    fun linkAt(page: Int, at: PdfPoint): PdfLinkGo? = links.getOrNull(page)?.firstOrNull { l ->
        at.x in l.rect.x0..l.rect.x1 && at.y in l.rect.y0..l.rect.y1
    }?.go

    /** Fills the field [name] with [input] (one undoable step). */
    fun fill(name: String, input: PdfFieldInput) = edit { it.fill(listOf(PdfFieldValue(name, input))) }

    // ---- Saving and signing ------------------------------------------

    /** Writes the edits into the core's copy and queues the conditional
     *  upload. Answers the upload's transfer id (none: nothing to save). */
    suspend fun save(): Long? = try {
        saveEdits()
    } catch (e: PdfException) {
        notice = e.words()
        null
    } catch (e: CoreException) {
        notice = e.words()
        null
    }

    /** Leave only once every edit is accounted for. A pending question
     *  belongs to this screen, even when the file is still unchanged. */
    enum class Close { Saved, Stay, Failed }

    /** Each failed attempt has its own identity, even for the same error.
     *  A late dismissal cannot clear the failure from a newer retry. */
    class CloseFailure(val words: String, val web: Boolean)
    var closeFailure by mutableStateOf<CloseFailure?>(null)
        private set

    fun answerClose(failure: CloseFailure): Boolean {
        if (closeFailure !== failure) return false
        closeFailure = null
        return true
    }

    /** An unchanged file succeeds. Snackbars, including an earlier
     *  success, say nothing about this particular save. */
    suspend fun saveForClose(web: Boolean = false): Close {
        if (closeFailure != null) return Close.Failed
        commitFieldText()
        val atStart = editCount
        val error = try {
            saveEdits()
            null
        } catch (e: PdfException) {
            e.words()
        } catch (e: CoreException) {
            e.words()
        }
        if (error != null) {
            closeFailure = CloseFailure(error, web)
            return Close.Failed
        }
        if (askSignatures || needsWeb || atStart != editCount || fieldText != originalText) return Close.Stay
        return Close.Saved
    }

    /** Signing needs to tell a failed save apart from an unchanged file. */
    private suspend fun saveEdits(): Long? {
        commitFieldText()
        settle()
        val upload = withContext(worker) {
            val d = doc ?: return@withContext null
            val path = local ?: return@withContext null
            if (d.isModified()) {
                d.saveTo(path)
                needsUpload = true
            }
            if (!needsUpload) return@withContext null
            core.saveEdit(entry.path, path).also {
                lastUpload = it
                needsUpload = false
                sendQueued()
            }
        }
        refreshHistory()
        return upload
    }

    /** Waits for the edits already queued, including the last field. */
    suspend fun settle() {
        edits.toList().joinAll()
    }

    /** The form's empty signature field a tap at [at] on [page] means
     *  (under it or a fingertip away), or null: there the signature goes
     *  into the field, as the web's Fill & Sign puts it. */
    suspend fun signatureField(page: Int, at: PdfPoint): PdfSignatureField? =
        withContext(worker) { doc?.signatureFieldNear(page.toUInt(), at) }

    /** The form's first empty signature field (where Sign starts), or null. */
    suspend fun firstSignatureField(): PdfSignatureField? = withContext(worker) { doc?.signatureFields()?.firstOrNull() }

    /** Why the PDF's own security settings refuse signing with [with] in a
     *  signature field ([inField]) or elsewhere on a page, in the words to
     *  show; null when allowed. Asked before any work, so a locked form's
     *  refusal is said when the person taps, not after the edits were sent. */
    suspend fun signRefusal(inField: Boolean, with: SignWith): String? =
        withContext(worker) { doc?.signRefusal(inField, with) }

    /** Signs the file with the saved signature [signature]: into the
     *  form's signature field `place.field` (the picture alone, Hearth's
     *  sign_field), or at [place] with [with]'s certificate or as a picture
     *  drawn there. What the PDF's settings refuse is said first, and
     *  nothing is sent; else the edits go first, then Hearth signs, then
     *  the signed file is shown. Answers the level reached, or null.
     *  [nameDate] off leaves the name and date off a certificate
     *  signature's box (the picture alone). */
    suspend fun sign(place: SignPlace, signature: Long, with: SignWith, nameDate: Boolean = true): String? {
        signRefusal(place.field != null, with)?.let {
            notice = it
            return null
        }
        useTool(Tool.Read)
        return try {
            val upload = saveEdits() ?: lastUpload
            if (askSignatures || needsWeb) return null
            val signed = coreCall { core.signPdf(entry.path, upload, place, signature, with, "", nameDate) }
            lastUpload = null
            local = signed.local
            val reopened = withContext(worker) { PdfDocument.open(signed.local, password) }
            show(reopened, File(signed.local))
            signed.level
        } catch (e: CoreException) {
            notice = e.words()
            null
        } catch (e: PdfException) {
            notice = e.words()
            null
        }
    }

    /** The person agreed that changing this signed PDF may make its
     *  signatures invalid (as the web asks); the edit is tried again. */
    fun agreeSignaturesMayBreak() {
        askSignatures = false
        val retry = pendingSigned ?: return
        pendingSigned = null
        // Track the retry immediately so even a prompt Close waits for it.
        edit { d ->
            d.agreeSignaturesMayBreak()
            retry(d)
        }
    }

    fun declineSignatures() {
        askSignatures = false
        if (pendingSigned != null && fieldText == originalText) {
            originalText = field?.let { fieldOrder.getOrNull(it)?.value?.firstOrNull() }.orEmpty()
            fieldText = originalText
        }
        pendingSigned = null
    }

    private var pendingSigned: ((PdfDocument) -> Unit)? = null

    /** Closes the document (after [save]). */
    fun close() {
        searchStop?.set(true)
        doc?.close()
        doc = null
    }

    // ---- The one way a change is made ----------------------------------

    /**
     * Runs [change] on the document, then writes the shown copy and has the
     * pages drawn again. A signed PDF asks first; a refusal is shown.
     */
    private fun edit(change: (PdfDocument) -> Unit) {
        val d = doc ?: return
        editCount++
        val job = scope.launch {
            val failed = withContext(worker) {
                try {
                    change(d)
                    d.writeShown(shownFile().path)
                    null
                } catch (e: PdfException.Signed) {
                    e
                } catch (e: PdfException) {
                    Log.w(TAG, "edit", e)
                    e
                }
            }
            when (failed) {
                null -> {
                    shown = shownFile()
                    version++
                    fields = withContext(worker) { d.formFields() }
                }
                is PdfException.Signed -> {
                    pendingSigned = change
                    askSignatures = true
                }
                is PdfException.NeedsScripts -> needsWeb = true
                else -> {
                    // A refused edit is reported even if saving the rest
                    // succeeded. Do not leave while reporting the refusal.
                    editCount++
                    notice = failed.words()
                }
            }
            refreshHistory()
        }
        edits += job
        job.invokeOnCompletion { scope.launch(Dispatchers.Main) { edits.remove(job) } }
    }

    /** Edits launched and not finished (main thread only). */
    private val edits = mutableListOf<Job>()

    private suspend fun refreshHistory() {
        val d = doc ?: return
        val (u, r) = withContext(worker) { d.canUndo() to d.canRedo() }
        canUndo = u
        canRedo = r
    }

    /** The copy the pages are drawn from while there are unsaved edits. */
    private fun shownFile() = File(File(cacheDir, "pdf-shown").apply { mkdirs() }, "${entry.id}.pdf")

    private fun style(c: InkColour, width: Double? = null) =
        PdfCommentStyle(color = PdfColor(c.red.toUByte(), c.green.toUByte(), c.blue.toUByte()), opacity = null, width = width)

    companion object {
        private const val TAG = "hearth.pdf"

        /** The pen's width and the shapes', in points (the web's pdf.js
         *  ink default is 1; a finger's line reads better a little wider). */
        const val PEN_WIDTH = 2.0
        const val SHAPE_WIDTH = 2.0

        /** How far from a comment the eraser still takes it, in points. */
        const val ERASER_REACH = 6.0
    }
}

/** What a press on the page does. */
enum class Tool(val mark: PdfFormMark? = null) {
    Read, Pen, Highlighter, Text, Rectangle, Oval, Line, Arrow, Eraser, Fill,
    Tick(PdfFormMark.TICK), Cross(PdfFormMark.CROSS), Dot(PdfFormMark.DOT),
}

/** The few colours the annotate bar offers (the web's defaults among them). */
enum class InkColour(val red: Int, val green: Int, val blue: Int) {
    Black(0x1b, 0x1b, 0x1b),
    Red(0xe3, 0x22, 0x22),
    Blue(0x1e, 0x6f, 0xd9),
    Green(0x2e, 0x9e, 0x5c),
    Yellow(0xff, 0xd4, 0x00),
}

/** A PDF refusal as the screen says it. */
fun PdfException.words(): String = when (this) {
    is PdfException.NotPermitted -> "The document does not allow $what"
    is PdfException.XfaForm -> "This form cannot be changed here"
    is PdfException.NeedsScripts -> "This form runs scripts"
    is PdfException.Signed -> "The document is signed"
    is PdfException.Unreadable -> "This PDF cannot be opened"
    is PdfException.BadValue -> reason
    else -> message.orEmpty()
}

/**
 * Keeps the open PDF across the activity's recreation (a turn of the
 * phone): one [PdfModel] at a time, closed when another opens, when the
 * screen closes, or with the session.
 */
class PdfHolder(private val core: HearthInterface, private val cacheDir: File, private val sendQueued: () -> Unit) : androidx.lifecycle.ViewModel() {
    var model: PdfModel? = null
        private set

    /** The model for [entry]: the one open when it is that file's. */
    fun open(entry: FileEntry): PdfModel {
        model?.takeIf { it.entry.path == entry.path }?.let { return it }
        model?.close()
        // From here to the first page on screen (PdfPages ends it).
        com.danvics.hearth.app.Timings.start(FIRST_PAGE)
        return PdfModel(core, entry, cacheDir, sendQueued, viewModelScope).also {
            model = it
            it.open()
        }
    }

    /** The screen closed (after saving). */
    fun closed() {
        model?.close()
        model = null
    }

    override fun onCleared() = closed()
}

