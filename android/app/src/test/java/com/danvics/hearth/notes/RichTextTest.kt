package com.danvics.hearth.notes

import com.danvics.hearth.core.NoteRun
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The editor's text model: marks through edits, typing, toggles, and
 *  the core's runs both ways. */
class RichTextTest {
    private fun run(text: String, bold: Boolean = false, link: String = "", chip: String = "", extra: String = "") =
        NoteRun(text, bold, false, false, false, false, false, link, chip, extra)

    private val bold = Marks(bold = true)

    @Test
    fun runsRoundTripWithBreaksChipsAndExtras() {
        val runs = listOf(run("Milk "), run("oat", bold = true), run(" next"), run("￼", chip = "\$x\$"), run("c", extra = "{\"m\":1}"))
        val s = StyledText.of(runs)
        assertEquals("Milk oat\nnext￼c", s.text)
        assertEquals(runs.map { it.text }.joinToString(""), s.runs().joinToString("") { it.text })
        // Neighbours with the same marks are joined; the chip and the extra keep theirs.
        assertEquals(listOf("Milk ", "oat", " next", "￼", "c"), s.runs().map { it.text })
        assertEquals("\$x\$", s.runs()[3].chip)
        assertEquals("{\"m\":1}", s.runs()[4].extra)
        // Code keeps its newlines as text.
        assertEquals("a\nb", StyledText.plain("a\nb").runs(code = true).single().text)
    }

    @Test
    fun typingTakesTheMarksBeforeTheCaret() {
        val s = StyledText("ab", listOf(Span(1, Marks.NONE), Span(1, bold)))
        assertEquals(bold, s.typingAt(2))
        assertEquals(Marks.NONE, s.typingAt(1))
        val typed = s.edit(2, 0, "c", s.typingAt(2))
        assertEquals(listOf(Span(1, Marks.NONE), Span(2, bold)), typed.spans)
        // A link does not grow at its end, but does inside.
        val l = StyledText("go x", listOf(Span(2, Marks(link = "https://a")), Span(2, Marks.NONE)))
        assertEquals("", l.typingAt(2).link)
        assertEquals("https://a", l.typingAt(1).link)
        // A chip is never typed into.
        val c = StyledText("￼", listOf(Span(1, Marks(chip = "\$y\$"))))
        assertEquals("", c.typingAt(1).chip)
    }

    @Test
    fun editsMoveAndCutMarks() {
        val s = StyledText("hello world", listOf(Span(5, bold), Span(6, Marks.NONE)))
        val cut = s.edit(3, 5, "", Marks.NONE)
        assertEquals("helrld", cut.text)
        assertEquals(listOf(Span(3, bold), Span(3, Marks.NONE)), cut.spans)
        val replaced = s.edit(0, 5, "Hi", Marks.NONE)
        assertEquals(listOf(Span(8, Marks.NONE)), replaced.spans)
    }

    @Test
    fun aToggleOverASelection() {
        val s = StyledText.plain("one two")
        val b = s.restyle(4, 7) { it.with(Mark.Bold, true) }
        assertTrue(b.allHave(4, 7, Mark.Bold))
        assertFalse(b.allHave(3, 7, Mark.Bold))
        val back = b.restyle(0, 7) { it.with(Mark.Bold, false) }
        assertEquals(listOf(Span(7, Marks.NONE)), back.spans)
    }

    @Test
    fun theChangeOfAnEditIsFoundExactly() {
        assertEquals(TextChange(4, 0, "x"), changeOf("abcd", "abcdx"))
        assertEquals(TextChange(1, 2, ""), changeOf("abcd", "ad", 1))
        // Typed between equal letters: the caret settles where.
        assertEquals(TextChange(0, 0, "a"), changeOf("aa", "aaa", 1))
        assertEquals(TextChange(2, 0, "a"), changeOf("aa", "aaa", 3))
        assertEquals(TextChange(0, 3, "xyz"), changeOf("abc", "xyz", 3))
    }
}
