package com.danvics.hearth.notes

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.NoteCell
import com.danvics.hearth.core.NoteEditorInterface
import com.danvics.hearth.core.NoteLine
import com.danvics.hearth.core.NoteLineKind
import com.danvics.hearth.core.NoteSplice
import com.danvics.hearth.core.notePaste
import com.danvics.hearth.core.notePasteTitle

/** A table's cell as the editor holds it ([key] names its field;
 *  [align] its column's alignment, "left", "center", "right" or empty). */
data class Cell(val key: Long, val header: Boolean, val styled: StyledText, val align: String = "")

/**
 * One line of the open page as the editor holds it: the core's [NoteLine]
 * with its text as [StyledText] and a [key] that names it while it lives
 * (the lazy list's item key and its field's), so a field keeps its caret
 * and IME state through edits around it and through others' changes.
 */
data class Line(
    val key: Long,
    val kind: NoteLineKind,
    val level: Int = 1,
    val depth: Int = 0,
    val cont: Boolean = false,
    val quote: Int = 0,
    val checked: Boolean = false,
    val styled: StyledText = StyledText.EMPTY,
    val src: String = "",
    val name: String = "",
    val language: String = "",
    val table: List<List<Cell>> = emptyList(),
    /** An opaque line's words (shown, not edited). */
    val other: String = "",
    /** What the editor does not show, handed back untouched. */
    val carry: String = "",
) {
    val isItem: Boolean get() = kind.isItem()
    val hasText: Boolean get() = kind.hasText()

    /** The line as the core takes it. */
    fun toNote(): NoteLine = NoteLine(
        kind = kind,
        level = level.toUByte(),
        depth = depth.toUInt(),
        cont = cont,
        quote = quote.toUInt(),
        checked = checked,
        runs = if (hasText) styled.runs(code = kind.keepsNewlines()) else emptyList(),
        src = src,
        name = name,
        language = language,
        table = table.map { row -> row.map { NoteCell(header = it.header, runs = it.styled.runs(), align = it.align) } },
        text = other,
        carry = carry,
    )
}

fun NoteLineKind.isItem(): Boolean = this == NoteLineKind.BULLET || this == NoteLineKind.NUMBERED || this == NoteLineKind.TASK

fun NoteLineKind.hasText(): Boolean =
    isItem() || this == NoteLineKind.PARAGRAPH || this == NoteLineKind.HEADING || this == NoteLineKind.CODE || this == NoteLineKind.MARKDOWN

/** Code and Markdown's source keep their own newlines (Return types one). */
fun NoteLineKind.keepsNewlines(): Boolean = this == NoteLineKind.CODE || this == NoteLineKind.MARKDOWN

/** The format sheet's text styles, as Apple Notes names them. */
enum class TextStyle { Title, Heading, Subheading, Body, Mono }

/** A request to put the caret in the line [key] at [caret] (the screen
 *  takes it once the line's field is shown); [title]: the title's field. */
data class Focus(val key: Long, val caret: Int, val title: Boolean = false)

/**
 * The open page's lines and every change the editor makes to them. Each
 * change is made to [lines] at once (what is drawn) and told to the core
 * as one splice (`NoteEditor.edit`); a correction the core answers (a
 * list's depth evened out) is applied over it. Others' changes come in
 * through [takeRemote] and land on the same lines, keeping their keys
 * where the line is still there, so carets stay put.
 *
 * Main thread only. Pure of Android's views: the rules (Return in a list,
 * Backspace at a line's start, indent, marks, tables) are JVM tests.
 */
class PageModel(private val editor: NoteEditorInterface) {
    /** What is drawn, in order. */
    val lines = mutableStateListOf<Line>()

    /** Where the caret goes next (the screen consumes it). */
    var focus by mutableStateOf<Focus?>(null)

    /** Marks chosen from the bar with nothing selected: what the next
     *  typed text takes. */
    var pending by mutableStateOf<Marks?>(null)

    val canEdit: Boolean = editor.canEdit()

    /** Undo and Redo have a step to take (the bar's buttons). The core
     *  keeps the person's own steps, never others' changes (history.rs). */
    var canUndo by mutableStateOf(false)
        private set
    var canRedo by mutableStateOf(false)
        private set

    /** The page's tags: its own list, then those only in its text. */
    var tags by mutableStateOf<List<String>>(emptyList())
        private set

    private var nextKey = 1L

    init {
        lines.addAll(editor.lines().map { lineOf(it, newKey()) })
        readTags()
    }

    fun newKey(): Long = nextKey++

    fun indexOf(key: Long): Int = lines.indexOfFirst { it.key == key }

    fun line(key: Long): Line? = lines.firstOrNull { it.key == key }

    /** Others' changes since the last call, applied. Called on the core's
     *  word and before every local change, so a change is always made to
     *  the lines the core holds. */
    fun takeRemote() {
        for (s in editor.takeRemote()) apply(s)
        steps()
    }

    // --- Undo -----------------------------------------------------------

    /** Takes back the person's last step; the caret goes where it was. */
    fun undo() = step(editor::undo)

    /** Makes the step last undone again. */
    fun redo() = step(editor::redo)

    /** The next change is a step of its own (a paste; the caret moved). */
    fun cutStep() = editor.undoCut()

    private fun step(take: () -> NoteSplice?) {
        takeRemote()
        val s = try {
            take()
        } catch (e: CoreException) {
            null
        }
        if (s != null) {
            pending = null
            apply(s)
            // The caret at the end of the last line the step put back (or
            // where the lines it took away were).
            val at = (s.at.toInt() + s.insert.size - 1).coerceIn(0, (lines.size - 1).coerceAtLeast(0))
            lines.getOrNull(at)?.let { l -> focus = Focus(if (l.kind == NoteLineKind.TABLE) l.table.firstOrNull()?.firstOrNull()?.key ?: l.key else l.key, l.styled.text.length) }
        }
        steps()
    }

    private fun steps() {
        canUndo = editor.canUndo()
        canRedo = editor.canRedo()
    }

    // --- Tags ---------------------------------------------------------

    /** The page's tags as the core has them now (it reads the whole text:
     *  the screen asks once typing pauses). */
    fun readTags() {
        tags = try {
            editor.tags()
        } catch (e: CoreException) {
            return
        }
    }

    /** The known tags to offer for what is [typed], without the page's. */
    fun tagsOffered(typed: String): List<String> = try {
        editor.tagsOffered(typed)
    } catch (e: CoreException) {
        emptyList()
    }

    /** Puts a tag, as [typed], on the page. */
    fun addTag(typed: String) {
        editor.addTag(typed)
        readTags()
    }

    /** Takes [tag] off the page: from its own list, and out of its text,
     *  where the word stays (a step for [undo]; the caret where it is). */
    fun removeTag(tag: String) {
        takeRemote()
        editor.removeTag(tag)?.let(::apply)
        steps()
        readTags()
    }

    /** Sends the tags put on and taken off. */
    suspend fun sendTags() = editor.sendTags()

    // --- Text ---------------------------------------------------------

    /**
     * The line [key]'s field changed by [change] (typed, deleted, pasted).
     * A Return (a '\n' typed outside code) splits the line instead; the
     * answer is the text the field must then hold.
     */
    fun type(key: Long, change: TextChange): String? {
        takeRemote()
        val i = indexOf(key).takeIf { it >= 0 } ?: return null
        val l = lines[i]
        if ('\n' in change.inserted && !l.kind.keepsNewlines()) return split(i, change)
        val typing = pending ?: l.styled.typingAt(change.at)
        if (change.inserted.isNotEmpty()) pending = null
        commit(i, 1, listOf(l.copy(styled = l.styled.edit(change.at, change.removed, change.inserted, typing))))
        return null
    }

    /**
     * A change holding Return: the line split at each '\n' (Apple Notes'
     * rules: a list item goes on as an item of the same list; Return on an
     * empty item leaves the list, one level at a time; after a heading
     * comes body text). Answers the text the field now holds.
     */
    private fun split(i: Int, change: TextChange): String {
        val l = lines[i]
        val typing = pending ?: l.styled.typingAt(change.at)
        pending = null
        val parts = change.inserted.split('\n')
        val base = l.styled.edit(change.at, change.removed, "", typing)
        val empty = base.text.isEmpty() && parts.all { it.isEmpty() } && parts.size == 2
        if (empty && (l.isItem || l.quote > 0)) {
            // Return on an empty item: out of the list (or one level up).
            val out = when {
                l.isItem && l.depth > 1 -> l.copy(depth = l.depth - 1)
                l.isItem -> l.copy(kind = NoteLineKind.PARAGRAPH, depth = 0, checked = false, cont = false)
                else -> l.copy(quote = l.quote - 1)
            }
            commit(i, 1, listOf(out))
            focus = Focus(l.key, 0)
            return ""
        }
        val head = base.slice(0, change.at)
        val tail = base.slice(change.at, base.text.length)
        fun piece(t: String) = if (t.isEmpty()) StyledText.EMPTY else StyledText(t, listOf(Span(t.length, typing)))
        val first = l.copy(styled = head + piece(parts.first()))
        val made = ArrayList<Line>()
        for ((n, p) in parts.withIndex().drop(1)) {
            val last = n == parts.lastIndex
            val text = if (last) piece(p) + tail else piece(p)
            val kind = when {
                l.isItem -> l.kind
                l.kind == NoteLineKind.HEADING && (!last || tail.text.isEmpty()) -> NoteLineKind.PARAGRAPH
                else -> l.kind
            }
            made.add(Line(newKey(), kind, level = l.level, depth = if (l.isItem) l.depth else 0, quote = l.quote, styled = text))
        }
        commit(i, 1, listOf(first) + made)
        val end = made.last()
        focus = Focus(end.key, parts.last().length)
        return first.styled.text
    }

    // --- Paste ----------------------------------------------------------

    /**
     * [pasted] (the clipboard as lines, read by the core as the web reads
     * a paste: `notesReadPaste`) put over [start]..[end] of the line
     * [key]; [text] is the clipboard's text, which code takes as it is.
     * The core says what the line becomes and where the caret ends; the
     * lines are put in and the caret asked there. False when the line is
     * gone.
     */
    fun paste(key: Long, start: Int, end: Int, pasted: List<NoteLine>, text: String): Boolean {
        takeRemote()
        // A paste is a step of its own, never run on with the typing.
        cutStep()
        val i = indexOf(key).takeIf { it >= 0 } ?: return false
        val l = lines[i]
        val size = l.styled.text.length
        val fitted = notePaste(l.toNote(), start.coerceIn(0, size).toUInt(), end.coerceIn(0, size).toUInt(), pasted, text)
        pending = null
        // The first line keeps the field it was pasted into.
        val made = fitted.lines.mapIndexed { n, note -> lineOf(note, if (n == 0 && note.kind.hasText()) l.key else newKey()) }
        commit(i, 1, made)
        made.getOrNull(fitted.caretLine.toInt())?.let { focus = Focus(it.key, fitted.caret.toInt()) }
        return true
    }

    /**
     * [pasted] put over [start]..[end] of [title]: the first pasted
     * line's words go into the title, the rest are the page's first lines
     * (a whole note pasted into a new page's empty title). Answers the
     * title and where its caret is; the caret goes to the pasted lines'
     * end when there are any.
     */
    fun pasteTitle(title: String, start: Int, end: Int, pasted: List<NoteLine>): Pair<String, Int> {
        takeRemote()
        val fitted = notePasteTitle(title, start.coerceIn(0, title.length).toUInt(), end.coerceIn(0, title.length).toUInt(), pasted)
        if (fitted.lines.isNotEmpty()) {
            val made = fitted.lines.map { lineOf(it, newKey()) }
            commit(0, 0, made)
            if (!fitted.inTitle) made.getOrNull(fitted.caretLine.toInt())?.let { focus = Focus(it.key, fitted.caret.toInt()) }
        }
        return fitted.title to if (fitted.inTitle) fitted.caret.toInt() else fitted.title.length
    }

    /**
     * Backspace with the caret at the line's start: a list item, heading,
     * code or quote becomes body text first (one level at a time); body
     * text joins the line above; a picture or file above goes; at the
     * page's first line the caret goes to the title.
     */
    fun backspaceAtStart(key: Long) {
        takeRemote()
        val i = indexOf(key).takeIf { it >= 0 } ?: return
        val l = lines[i]
        val plainer = when {
            l.isItem && l.depth > 1 -> l.copy(depth = l.depth - 1)
            l.isItem -> l.copy(kind = NoteLineKind.PARAGRAPH, depth = 0, checked = false)
            l.kind == NoteLineKind.HEADING || l.kind == NoteLineKind.CODE -> l.copy(kind = NoteLineKind.PARAGRAPH)
            l.quote > 0 -> l.copy(quote = l.quote - 1)
            l.cont -> l.copy(cont = false, depth = 0)
            else -> null
        }
        if (plainer != null) {
            commit(i, 1, listOf(plainer))
            focus = Focus(l.key, 0)
            return
        }
        val prev = lines.getOrNull(i - 1)
        when {
            prev == null -> focus = Focus(0, Int.MAX_VALUE, title = true)
            prev.hasText -> {
                val at = prev.styled.text.length
                commit(i - 1, 2, listOf(prev.copy(styled = prev.styled + l.styled)))
                focus = Focus(prev.key, at)
            }
            l.styled.text.isEmpty() -> {
                // An empty line under a picture: the line goes, the caret
                // to the text line before the picture.
                commit(i, 1, emptyList())
                val before = (i - 1 downTo 0).firstOrNull { lines[it].hasText }
                focus = if (before != null) Focus(lines[before].key, Int.MAX_VALUE) else Focus(0, Int.MAX_VALUE, title = true)
            }
            else -> {
                commit(i - 1, 1, emptyList())
                focus = Focus(l.key, 0)
            }
        }
    }

    /** Return in the title: the caret to the first line (a text line is
     *  made when the page starts with something else). */
    fun enterFromTitle() {
        takeRemote()
        val first = lines.firstOrNull()
        if (first != null && first.hasText) {
            focus = Focus(first.key, 0)
        } else {
            val l = Line(newKey(), NoteLineKind.PARAGRAPH)
            commit(0, 0, listOf(l))
            focus = Focus(l.key, 0)
        }
    }

    // --- Line formats ---------------------------------------------------

    /** The format sheet's style on the line [key]. */
    fun setStyle(key: Long, style: TextStyle) = change(key) { l ->
        val base = l.copy(depth = 0, cont = false, checked = false)
        when (style) {
            TextStyle.Title -> base.copy(kind = NoteLineKind.HEADING, level = 1)
            TextStyle.Heading -> base.copy(kind = NoteLineKind.HEADING, level = 2)
            TextStyle.Subheading -> base.copy(kind = NoteLineKind.HEADING, level = 3)
            TextStyle.Body -> base.copy(kind = NoteLineKind.PARAGRAPH)
            TextStyle.Mono -> base.copy(kind = NoteLineKind.CODE)
        }
    }

    /** The style the line [key] has, for the sheet's choice. */
    fun styleOf(key: Long): TextStyle? = line(key)?.let { l ->
        when (l.kind) {
            NoteLineKind.HEADING -> when (l.level) {
                1 -> TextStyle.Title
                2 -> TextStyle.Heading
                else -> TextStyle.Subheading
            }
            NoteLineKind.CODE -> TextStyle.Mono
            NoteLineKind.PARAGRAPH -> TextStyle.Body
            else -> null
        }
    }

    /** A bulleted, numbered or checklist item, or back to body text when
     *  it is already one of that kind. */
    fun toggleList(key: Long, kind: NoteLineKind) = change(key) { l ->
        if (l.kind == kind) {
            l.copy(kind = NoteLineKind.PARAGRAPH, depth = 0, checked = false)
        } else {
            l.copy(kind = kind, depth = if (l.isItem) l.depth else 1, checked = false, level = 1, cont = false)
        }
    }

    /** A quote, or out of it. */
    fun toggleQuote(key: Long) = change(key) { l -> l.copy(quote = if (l.quote > 0) 0 else 1) }

    /** An item one level in ([by] 1) or out (-1): never deeper than one
     *  under the item above, never out of the list. */
    fun indent(key: Long, by: Int) = change(key) { l ->
        if (!l.isItem) return@change l
        val i = indexOf(key)
        val above = lines.getOrNull(i - 1)?.takeIf { it.isItem }
        val most = (above?.depth ?: 0) + 1
        l.copy(depth = (l.depth + by).coerceIn(1, maxOf(1, most)))
    }

    /** Ticks or unticks a checklist item. */
    fun toggleChecked(key: Long) = change(key) { l -> if (l.kind == NoteLineKind.TASK) l.copy(checked = !l.checked) else l }

    /**
     * [mark] over [start]..[end] of the line [key]: on unless every
     * character has it. With nothing selected it is what the next typed
     * text takes.
     */
    fun toggleMark(key: Long, start: Int, end: Int, mark: Mark) {
        val l = line(key) ?: return
        if (start >= end) {
            val now = pending ?: l.styled.typingAt(start)
            pending = now.with(mark, !now.has(mark))
            return
        }
        val on = !l.styled.allHave(start, end, mark)
        change(key) { it.copy(styled = it.styled.restyle(start, end) { m -> m.with(mark, on) }) }
    }

    /** Whether [mark] is on at the caret or over the whole selection. */
    fun markOn(key: Long, start: Int, end: Int, mark: Mark): Boolean {
        val l = line(key) ?: return false
        return if (start >= end) (pending ?: l.styled.typingAt(start)).has(mark) else l.styled.allHave(start, end, mark)
    }

    /** A link to [url] over [start]..[end] (empty [url]: the link goes). */
    fun setLink(key: Long, start: Int, end: Int, url: String) {
        if (start >= end) return
        change(key) { it.copy(styled = it.styled.restyle(start, end) { m -> m.copy(link = url) }) }
    }

    /** The line [key] made again by [f] and told to the core. */
    private fun change(key: Long, f: (Line) -> Line) {
        takeRemote()
        val i = indexOf(key).takeIf { it >= 0 } ?: return
        val now = f(lines[i])
        if (now != lines[i]) commit(i, 1, listOf(now))
    }

    // --- Blocks -------------------------------------------------------

    /**
     * Puts [block] (a table, picture, file, drawing) after the line
     * [after] (null: at the end), in place of it when that line is empty
     * body text; a body line follows it when nothing to type in does, and
     * the caret goes there.
     */
    fun insertBlock(after: Long?, block: Line) {
        takeRemote()
        val i = after?.let(::indexOf)?.takeIf { it >= 0 }
        val replace = i != null && lines[i].kind == NoteLineKind.PARAGRAPH && lines[i].styled.text.isEmpty() && lines[i].quote == 0
        val at = when {
            i == null -> lines.size
            replace -> i
            else -> i + 1
        }
        val next = lines.getOrNull(if (replace) at + 1 else at)
        val trail = if (!block.hasText && (next == null || !next.hasText)) Line(newKey(), NoteLineKind.PARAGRAPH) else null
        commit(at, if (replace) 1 else 0, listOfNotNull(block, trail))
        focus = Focus(if (block.hasText) block.key else (trail ?: next)!!.key, 0)
    }

    /** A new table, two by two. */
    fun newTable(): Line = Line(
        newKey(), NoteLineKind.TABLE,
        table = List(2) { List(2) { Cell(newKey(), false, StyledText.EMPTY) } },
    )

    /** Removes the line [key]. */
    fun remove(key: Long) {
        takeRemote()
        val i = indexOf(key).takeIf { it >= 0 } ?: return
        commit(i, 1, emptyList())
    }

    /** The table [key]'s cell [row], [col] changed by [change]. A Return
     *  in a cell moves to the cell below (a new row from the last). */
    fun typeCell(key: Long, row: Int, col: Int, change: TextChange) {
        if ('\n' in change.inserted) {
            val l = line(key) ?: return
            if (row == l.table.lastIndex) addRow(key, row)
            line(key)?.table?.getOrNull(row + 1)?.getOrNull(col)?.let { focus = Focus(it.key, 0) }
            return
        }
        tableChange(key) { t ->
            t.mapIndexed { r, cells ->
                if (r != row) cells else cells.mapIndexed { c, cell ->
                    if (c != col) cell else {
                        val typing = cell.styled.typingAt(change.at)
                        cell.copy(styled = cell.styled.edit(change.at, change.removed, change.inserted, typing))
                    }
                }
            }
        }
    }

    /** A row after [row], each cell aligned as its column (the first
     *  row's cell above it). */
    fun addRow(key: Long, row: Int) = tableChange(key) { t ->
        val width = t.firstOrNull()?.size ?: 1
        t.take(row + 1) + listOf(List(width) { c -> Cell(newKey(), false, StyledText.EMPTY, t.firstOrNull()?.getOrNull(c)?.align ?: "") }) + t.drop(row + 1)
    }

    /** A column after [col], with no alignment of its own. */
    fun addColumn(key: Long, col: Int) = tableChange(key) { t ->
        t.map { cells -> cells.take(col + 1) + Cell(newKey(), cells.firstOrNull()?.header == true && cells.all { it.header }, StyledText.EMPTY) + cells.drop(col + 1) }
    }

    /** Removes row [row]; the table goes with its last row. */
    fun deleteRow(key: Long, row: Int) {
        val l = line(key) ?: return
        if (l.table.size <= 1) return remove(key)
        tableChange(key) { t -> t.filterIndexed { r, _ -> r != row } }
    }

    /** Removes column [col]; the table goes with its last column. */
    fun deleteColumn(key: Long, col: Int) {
        val l = line(key) ?: return
        if ((l.table.firstOrNull()?.size ?: 0) <= 1) return remove(key)
        tableChange(key) { t -> t.map { cells -> cells.filterIndexed { c, _ -> c != col } } }
    }

    private fun tableChange(key: Long, f: (List<List<Cell>>) -> List<List<Cell>>) = change(key) { it.copy(table = f(it.table)) }

    // --- The core -----------------------------------------------------

    /**
     * [remove] lines at [at] gave way to [insert]: drawn at once, told to
     * the core, its correction applied. A page that cannot be edited
     * (read only) keeps the core's lines: the refusal puts them back.
     */
    private fun commit(at: Int, remove: Int, insert: List<Line>) {
        replace(at, remove, insert)
        val fix = try {
            editor.edit(at.toUInt(), remove.toUInt(), insert.map { it.toNote() })
        } catch (e: CoreException) {
            lines.clear()
            lines.addAll(editor.lines().map { lineOf(it, newKey()) })
            steps()
            return
        }
        fix?.let(::apply)
        steps()
    }

    /** A splice from the core (a correction or another's change), landing
     *  on the lines with their keys kept where the line is still one of
     *  the same sort, so its field keeps its caret. */
    fun apply(s: NoteSplice) {
        val at = s.at.toInt()
        val remove = s.remove.toInt().coerceAtMost(lines.size - at)
        val old = lines.subList(at, at + remove).toList()
        val made = s.insert.mapIndexed { n, note ->
            val prev = old.getOrNull(n)
            val key = if (prev != null && (prev.kind == note.kind || (prev.hasText && note.kind.hasText()))) prev.key else newKey()
            lineOf(note, key, prev?.table)
        }
        replace(at, remove, made)
    }

    private fun replace(at: Int, remove: Int, insert: List<Line>) {
        if (remove == insert.size) {
            for ((n, l) in insert.withIndex()) if (lines[at + n] != l) lines[at + n] = l
            return
        }
        if (remove > 0) lines.removeRange(at, at + remove)
        lines.addAll(at, insert)
    }

    /** The core's line as the editor's, keeping the cells' keys of
     *  [cellsWere] where the table still has those cells. */
    private fun lineOf(n: NoteLine, key: Long, cellsWere: List<List<Cell>>? = null): Line = Line(
        key = key,
        kind = n.kind,
        level = n.level.toInt(),
        depth = n.depth.toInt(),
        cont = n.cont,
        quote = n.quote.toInt(),
        checked = n.checked,
        styled = StyledText.of(n.runs),
        src = n.src,
        name = n.name,
        language = n.language,
        table = n.table.mapIndexed { r, row ->
            row.mapIndexed { c, cell -> Cell(cellsWere?.getOrNull(r)?.getOrNull(c)?.key ?: newKey(), cell.header, StyledText.of(cell.runs), cell.align) }
        },
        other = n.text,
        carry = n.carry,
    )

}

/** Each numbered item's number (0 for other lines): items count on from
 *  the item above at the same depth, deeper items between them included,
 *  and start again after anything that is not part of the list. */
fun numbering(lines: List<Line>): IntArray {
    val out = IntArray(lines.size)
    // The count so far at each depth.
    val counts = IntArray(16)
    for ((i, l) in lines.withIndex()) {
        if (!l.isItem) {
            if (!l.cont) counts.fill(0)
            continue
        }
        val d = l.depth.coerceIn(1, counts.size - 1)
        // Deeper lists end when a shallower item comes.
        for (k in d + 1 until counts.size) counts[k] = 0
        if (l.kind == NoteLineKind.NUMBERED) {
            counts[d] += 1
            out[i] = counts[d]
        } else {
            counts[d] = 0
        }
    }
    return out
}

/** The numbered items' numbers by their keys (other lines have none). */
fun numbersByKey(lines: List<Line>): Map<Long, Int> {
    val n = numbering(lines)
    val out = HashMap<Long, Int>()
    for ((i, l) in lines.withIndex()) if (n[i] != 0) out[l.key] = n[i]
    return out
}

/** The page's words as plain text (sharing): the title, then each line,
 *  items with their marks. */
fun plainText(title: String, lines: List<Line>): String = buildString {
    if (title.isNotBlank()) appendLine(title)
    val numbers = numbering(lines)
    for ((i, l) in lines.withIndex()) {
        val indent = "    ".repeat((l.depth - 1).coerceAtLeast(0))
        val text = l.styled.text
        when (l.kind) {
            NoteLineKind.BULLET -> appendLine("$indent• $text")
            NoteLineKind.NUMBERED -> appendLine("$indent${numbers[i]}. $text")
            NoteLineKind.TASK -> appendLine("$indent${if (l.checked) "☑" else "☐"} $text")
            NoteLineKind.TABLE -> l.table.forEach { row -> appendLine(row.joinToString("\t") { it.styled.text }) }
            NoteLineKind.IMAGE, NoteLineKind.ATTACHMENT -> appendLine(l.name)
            NoteLineKind.RULE -> appendLine("—")
            NoteLineKind.OTHER -> appendLine(l.other)
            NoteLineKind.INK, NoteLineKind.SKETCH -> Unit
            else -> appendLine(text)
        }
    }
}.trimEnd()
