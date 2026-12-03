package com.danvics.hearth.notes

import com.danvics.hearth.core.NoteRun

/**
 * A line's text as the editor holds it: the plain text a text field
 * edits, and its marks as a partition of that text into spans ([Span]:
 * a length and the [Marks] over it). Pure and immutable, so every rule
 * (what typing inherits, how an edit shifts the marks, what a toggle
 * does over a selection) is a JVM test, and the field's own state never
 * has to carry styles through the IME.
 *
 * In the field a hard break (the core's U+2028) is a '\n': Android's text
 * layout breaks lines only there. Code keeps its own '\n' as written.
 */
data class Marks(
    val bold: Boolean = false,
    val italic: Boolean = false,
    val underline: Boolean = false,
    val strike: Boolean = false,
    val code: Boolean = false,
    val highlight: Boolean = false,
    /** A link's address, or empty. */
    val link: String = "",
    /** A Markdown chip's source (the span is its one U+FFFC), or empty. */
    val chip: String = "",
    /** What the editor does not show (other marks), handed back as it came. */
    val extra: String = "",
) {
    companion object {
        val NONE = Marks()
    }
}

/** [len] characters with the same [marks]. */
data class Span(val len: Int, val marks: Marks)

/** The marks an editor toggles from its bar. */
enum class Mark { Bold, Italic, Underline, Strike }

/** [marks] with [mark] set to [on]. */
fun Marks.with(mark: Mark, on: Boolean): Marks = when (mark) {
    Mark.Bold -> copy(bold = on)
    Mark.Italic -> copy(italic = on)
    Mark.Underline -> copy(underline = on)
    Mark.Strike -> copy(strike = on)
}

/** Whether [mark] is set. */
fun Marks.has(mark: Mark): Boolean = when (mark) {
    Mark.Bold -> bold
    Mark.Italic -> italic
    Mark.Underline -> underline
    Mark.Strike -> strike
}

/** A line's text and its spans (the spans' lengths add up to the text's). */
data class StyledText(val text: String, val spans: List<Span>) {
    init {
        require(spans.sumOf { it.len } == text.length) { "spans cover ${spans.sumOf { it.len }} of ${text.length}" }
    }

    companion object {
        val EMPTY = StyledText("", emptyList())

        /** Plain text with no marks. */
        fun plain(text: String) = StyledText(text, if (text.isEmpty()) emptyList() else listOf(Span(text.length, Marks.NONE)))

        /** The core's runs as the field's text (hard breaks as '\n'). */
        fun of(runs: List<NoteRun>): StyledText {
            val sb = StringBuilder()
            val spans = ArrayList<Span>(runs.size)
            for (r in runs) {
                if (r.text.isEmpty()) continue
                sb.append(r.text.replace(BREAK, '\n'))
                spans.add(Span(r.text.length, Marks(r.bold, r.italic, r.underline, r.strike, r.code, r.highlight, r.link, r.chip, r.extra)))
            }
            return StyledText(sb.toString(), merged(spans))
        }
    }

    /** The runs the core takes: neighbours with the same marks joined,
     *  '\n' back to the core's hard break unless [code] (code keeps its
     *  newlines as text). */
    fun runs(code: Boolean = false): List<NoteRun> {
        val out = ArrayList<NoteRun>(spans.size)
        var at = 0
        for (s in spans) {
            val t = text.substring(at, at + s.len)
            at += s.len
            val m = s.marks
            out.add(
                NoteRun(
                    text = if (code) t else t.replace('\n', BREAK),
                    bold = m.bold, italic = m.italic, underline = m.underline, strike = m.strike,
                    code = m.code, highlight = m.highlight, link = m.link, chip = m.chip, extra = m.extra,
                ),
            )
        }
        return out
    }

    /** The marks of the character at [index] (none past the end). */
    fun marksAt(index: Int): Marks {
        var at = 0
        for (s in spans) {
            if (index < at + s.len) return s.marks
            at += s.len
        }
        return Marks.NONE
    }

    /**
     * What text typed at [caret] takes: the marks of the character before
     * it (the first one's at the start), as ProseMirror's inclusive marks
     * do, but never a chip (it is one character) and not a link at its
     * end (links do not grow as one types after them).
     */
    fun typingAt(caret: Int): Marks {
        if (text.isEmpty()) return Marks.NONE
        val before = if (caret > 0) marksAt(caret - 1) else marksAt(0)
        val after = if (caret < text.length) marksAt(caret) else Marks.NONE
        val link = if (caret > 0 && before.link.isNotEmpty() && after.link != before.link) "" else before.link
        return before.copy(chip = "", link = link)
    }

    /** [remove] characters at [at] replaced by [insert], which takes
     *  [typing]'s marks. */
    fun edit(at: Int, remove: Int, insert: String, typing: Marks): StyledText {
        require(at >= 0 && remove >= 0 && at + remove <= text.length) { "edit $at+$remove of ${text.length}" }
        val mid = if (insert.isEmpty()) EMPTY else StyledText(insert, listOf(Span(insert.length, typing)))
        return slice(0, at) + mid + slice(at + remove, text.length)
    }

    /** [transform] applied to the marks over [start]..[end]. */
    fun restyle(start: Int, end: Int, transform: (Marks) -> Marks): StyledText {
        if (start >= end) return this
        val out = ArrayList<Span>(spans.size + 2)
        var pos = 0
        for (s in spans) {
            val a = pos
            val b = pos + s.len
            pos = b
            val x0 = start.coerceIn(a, b)
            val x1 = end.coerceIn(a, b)
            if (x0 > a) out.add(Span(x0 - a, s.marks))
            if (x1 > x0) out.add(Span(x1 - x0, transform(s.marks)))
            if (b > x1) out.add(Span(b - x1, s.marks))
        }
        return StyledText(text, merged(out))
    }

    /** Whether every character of [start]..[end] has [mark]. */
    fun allHave(start: Int, end: Int, mark: Mark): Boolean {
        if (start >= end) return false
        var pos = 0
        for (s in spans) {
            val a = pos
            val b = pos + s.len
            pos = b
            if (b <= start || a >= end) continue
            if (!s.marks.has(mark)) return false
        }
        return true
    }

    /** The part [start]..[end]. */
    fun slice(start: Int, end: Int): StyledText {
        val out = ArrayList<Span>()
        var pos = 0
        for (s in spans) {
            val a = maxOf(pos, start)
            val b = minOf(pos + s.len, end)
            if (b > a) out.add(Span(b - a, s.marks))
            pos += s.len
        }
        return StyledText(text.substring(start, end), merged(out))
    }

    /** This text followed by [other]. */
    operator fun plus(other: StyledText): StyledText = StyledText(text + other.text, merged(spans + other.spans))
}

/** Spans with neighbours of the same marks joined and empty ones gone;
 *  chips stay one span each. */
internal fun merged(spans: List<Span>): List<Span> {
    val out = ArrayList<Span>(spans.size)
    for (s in spans) {
        if (s.len == 0) continue
        val last = out.lastOrNull()
        if (last != null && last.marks == s.marks && s.marks.chip.isEmpty()) {
            out[out.size - 1] = Span(last.len + s.len, s.marks)
        } else {
            out.add(s)
        }
    }
    return out
}

/** The core's hard break inside a line. */
const val BREAK = ' '

/** The core's chip character. */
const val CHIP = '￼'

/**
 * The one change between [old] and [new]: where it starts, how many
 * characters of [old] went and what came in their place. Typing makes
 * one change per call, so the common start and end find it exactly; the
 * caret ([caret], after the change) settles which of two equal neighbours
 * changed ("aa" to "aaa").
 */
data class TextChange(val at: Int, val removed: Int, val inserted: String)

fun changeOf(old: CharSequence, new: CharSequence, caret: Int = new.length): TextChange {
    // An insertion ends at the caret, so it starts no later than this.
    val limit = (caret - maxOf(new.length - old.length, 0)).coerceAtLeast(0)
    var p = 0
    while (p < minOf(old.length, new.length, limit) && old[p] == new[p]) p++
    var s = 0
    while (s < old.length - p && s < new.length - p && old[old.length - 1 - s] == new[new.length - 1 - s]) s++
    return TextChange(p, old.length - p - s, new.subSequence(p, new.length - s).toString())
}
