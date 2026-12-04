package com.danvics.hearth.notes

import com.danvics.hearth.StandIn
import com.danvics.hearth.core.NoteLineKind
import com.danvics.hearth.testCore
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/**
 * The editor's rules on a real page: a new note on the device (the core
 * keeps it until it has words), changed through [PageModel] as the
 * fields change it; after each step the core holds what is drawn.
 */
class PageModelTest {
    @get:Rule val tmp = TemporaryFolder()

    private fun page(block: (PageModel) -> Unit): Unit = runBlocking {
        StandIn().use { s ->
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            core.notesRefresh()
            val id = core.notesNew(4101, false)
            val editor = core.notesOpen(id)
            val page = PageModel(editor)
            block(page)
            // What is drawn is what the core holds.
            assertEquals(page.lines.map { it.kind to it.styled.text }, editor.lines().map { l -> l.kind to StyledText.of(l.runs).text })
            assertEquals(page.lines.map { it.checked to it.depth }, editor.lines().map { it.checked to it.depth.toInt() })
            editor.closePage()
        }
    }

    /** Types [text] at the end of the line [key] as a field would. */
    private fun PageModel.typeAtEnd(key: Long, text: String): String? {
        val at = line(key)!!.styled.text.length
        return type(key, TextChange(at, 0, text))
    }

    @Test
    fun checklistReturnAndLeaving() = page { p ->
        val first = p.lines.single().key
        p.typeAtEnd(first, "Milk")
        p.toggleList(first, NoteLineKind.TASK)
        assertEquals(NoteLineKind.TASK to 1, p.lines[0].kind to p.lines[0].depth)
        // Return at the end: a new, unticked item, the caret in it.
        p.toggleChecked(first)
        assertEquals("Milk", p.typeAtEnd(first, "\n"))
        assertEquals(2, p.lines.size)
        val second = p.lines[1]
        assertEquals(NoteLineKind.TASK, second.kind)
        assertTrue(!second.checked && second.styled.text.isEmpty())
        assertEquals(second.key, p.focus?.key)
        // Return on the empty item leaves the list.
        assertEquals("", p.typeAtEnd(second.key, "\n"))
        assertEquals(NoteLineKind.PARAGRAPH, p.lines[1].kind)
        assertEquals(2, p.lines.size)
    }

    @Test
    fun returnSplitsAndBackspaceJoins() = page { p ->
        val k = p.lines.single().key
        p.typeAtEnd(k, "Hello world")
        p.toggleMark(k, 0, 5, Mark.Bold)
        // Return in the middle: the second half goes on its own line,
        // with its marks.
        assertEquals("Hello", p.type(k, TextChange(5, 1, "\n")))
        assertEquals(listOf("Hello", "world"), p.lines.map { it.styled.text })
        assertTrue(p.lines[0].styled.allHave(0, 5, Mark.Bold))
        // Backspace at the second line's start joins them again.
        p.backspaceAtStart(p.lines[1].key)
        assertEquals(listOf("Helloworld"), p.lines.map { it.styled.text })
        assertEquals(Focus(k, 5), p.focus)
    }

    @Test
    fun aHeadingIsFollowedByBodyAndListsIndent() = page { p ->
        val k = p.lines.single().key
        p.typeAtEnd(k, "Plan")
        p.setStyle(k, TextStyle.Heading)
        p.typeAtEnd(k, "\n")
        assertEquals(NoteLineKind.PARAGRAPH, p.lines[1].kind)
        val a = p.lines[1].key
        p.typeAtEnd(a, "One")
        p.toggleList(a, NoteLineKind.NUMBERED)
        p.typeAtEnd(a, "\n")
        val b = p.lines[2].key
        p.typeAtEnd(b, "Two")
        p.typeAtEnd(b, "\n")
        val c = p.lines[3].key
        p.typeAtEnd(c, "Two a")
        p.indent(c, 1)
        // Never deeper than one under the item above.
        p.indent(c, 1)
        assertEquals(2, p.lines[3].depth)
        assertEquals(listOf(0, 1, 2, 1), numbering(p.lines).toList())
        // Backspace at an indented item's start: out one level, then body.
        p.backspaceAtStart(c)
        assertEquals(1, p.lines[3].depth)
        p.backspaceAtStart(c)
        assertEquals(NoteLineKind.PARAGRAPH, p.lines[3].kind)
    }

    @Test
    fun tablesAreEditedInPlace() = page { p ->
        val k = p.lines.single().key
        p.typeAtEnd(k, "Prices")
        p.insertBlock(k, p.newTable())
        val t = p.lines[1]
        assertEquals(NoteLineKind.TABLE, t.kind)
        // A text line follows the table, the caret in it.
        assertEquals(NoteLineKind.PARAGRAPH, p.lines[2].kind)
        p.typeCell(t.key, 0, 0, TextChange(0, 0, "Bread"))
        p.addRow(t.key, 1)
        p.addColumn(t.key, 1)
        val now = p.line(t.key)!!
        assertEquals(3, now.table.size)
        assertEquals(3, now.table[0].size)
        assertEquals("Bread", now.table[0][0].styled.text)
        // The cell keeps its key (its field) through the change.
        assertEquals(t.table[0][0].key, now.table[0][0].key)
        p.deleteColumn(t.key, 2)
        assertEquals(2, p.line(t.key)!!.table[0].size)
    }

    @Test
    fun pendingMarksAreWhatTheNextTextTakes() = page { p ->
        val k = p.lines.single().key
        p.typeAtEnd(k, "a ")
        p.toggleMark(k, 2, 2, Mark.Italic)
        assertTrue(p.markOn(k, 2, 2, Mark.Italic))
        p.typeAtEnd(k, "b")
        assertEquals(listOf(Span(2, Marks.NONE), Span(1, Marks(italic = true))), p.lines[0].styled.spans)
    }
}
