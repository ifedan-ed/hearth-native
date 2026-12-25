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

    /**
     * Paste, with the stand-in answering for Hearth's reader: Markdown
     * pasted into the middle of a line splits it and becomes the note's
     * formatting; formatted HTML keeps its marks; plain stays as it is;
     * a paste into the title names the note. After each, the core holds
     * what is drawn.
     */
    @Test
    fun pastesBecomeFormatting(): Unit = runBlocking {
        StandIn().use { s ->
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            core.notesRefresh()
            val editor = core.notesOpen(core.notesNew(4101, false))
            val p = PageModel(editor)
            val k = p.lines.single().key
            p.typeAtEnd(k, "Hello world")
            val text = "one\n\n## Two\n\n- [x] done\n- [ ] open\n  - [ ] under\n\n| a | b |\n| --- | --- |\n| 1 | 2 |\n\nend"
            assertTrue(p.paste(k, 6, 6, core.notesReadPaste(text, "", false), text))
            assertEquals(
                listOf(
                    NoteLineKind.PARAGRAPH to "Hello one", NoteLineKind.HEADING to "Two", NoteLineKind.TASK to "done",
                    NoteLineKind.TASK to "open", NoteLineKind.TASK to "under", NoteLineKind.TABLE to "", NoteLineKind.PARAGRAPH to "endworld",
                ),
                p.lines.map { it.kind to it.styled.text },
            )
            assertEquals(listOf(true, false, false), p.lines.subList(2, 5).map { it.checked })
            assertEquals(listOf(1, 1, 2), p.lines.subList(2, 5).map { it.depth })
            assertEquals(listOf("a", "b", "1", "2"), p.lines[5].table.flatten().map { it.styled.text })
            // The caret is where the paste ended.
            assertEquals(p.lines.last().key to 3, p.focus?.let { it.key to it.caret })

            // Formatted HTML: its marks and its link, read without Hearth.
            val last = p.lines.last().key
            val html = "<p> <b>bold</b> and <a href=\"https://example.org/x\">a link</a></p>"
            p.paste(last, 3, 3, core.notesReadPaste("bold and a link", html, false), "bold and a link")
            val line = p.lines.last().styled
            assertEquals("endbold and a linkworld", line.text)
            assertTrue(line.marksAt(3).bold && !line.marksAt(8).bold)
            assertEquals("https://example.org/x", line.marksAt(12).link)

            // Plain: the signs stay, a line per line.
            val plain = "# not a heading\n- not an item"
            p.paste(p.lines.first().key, 0, 0, core.notesReadPaste(plain, "", true), plain)
            assertEquals(listOf(NoteLineKind.PARAGRAPH to "# not a heading", NoteLineKind.PARAGRAPH to "- not an itemHello one"), p.lines.take(2).map { it.kind to it.styled.text })

            // Into the title: the first line names the note, the rest is its start.
            val note = "# Trip\n\n- pack"
            val (title, _) = p.pasteTitle("", 0, 0, core.notesReadPaste(note, "", false))
            assertEquals("Trip", title)
            assertEquals(NoteLineKind.BULLET to "pack", p.lines.first().let { it.kind to it.styled.text })

            assertEquals(p.lines.map { it.kind to it.styled.text }, editor.lines().map { l -> l.kind to StyledText.of(l.runs).text })
            assertEquals(p.lines.map { it.checked to it.depth }, editor.lines().map { it.checked to it.depth.toInt() })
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

    /** A column's alignment stays with it: typing keeps it, a new row
     *  takes its columns', a new column has none, deleting a column moves
     *  the others' with them; the core gets each cell's. */
    @Test
    fun tablesKeepTheirAlignment() = page { p ->
        val k = p.lines.single().key
        p.typeAtEnd(k, "Prices")
        p.insertBlock(k, p.newTable())
        val at = p.lines.indexOfFirst { it.kind == NoteLineKind.TABLE }
        val key = p.lines[at].key
        val aligns = { p.line(key)!!.table.map { row -> row.map { it.align } } }
        // As a page read from Hearth would have it.
        p.lines[at] = p.lines[at].copy(table = p.lines[at].table.map { row -> listOf(row[0].copy(align = "center"), row[1].copy(align = "right")) })
        p.typeCell(key, 1, 1, TextChange(0, 0, "9.50"))
        assertEquals(listOf("center", "right"), aligns()[1])
        p.addRow(key, 1)
        assertEquals(listOf("center", "right"), aligns()[2])
        p.addColumn(key, 0)
        assertEquals(List(3) { listOf("center", "", "right") }, aligns())
        p.deleteColumn(key, 0)
        assertEquals(List(3) { listOf("", "right") }, aligns())
        assertEquals(listOf("", "right"), p.line(key)!!.toNote().table[0].map { it.align })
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

    /**
     * Undo and Redo take the person's steps back one at a time and make
     * them again: typing, a mark, a checklist and its tick, a table and a
     * cell typed in, a paste. The buttons' states follow.
     */
    @Test
    fun undoAndRedoTakeEachStep() = page { p ->
        val k = p.lines.single().key
        assertTrue(!p.canUndo && !p.canRedo)
        p.typeAtEnd(k, "Milk")
        p.toggleMark(k, 0, 4, Mark.Bold)
        p.toggleList(k, NoteLineKind.TASK)
        p.toggleChecked(k)
        p.insertBlock(k, p.newTable())
        val table = p.lines.first { it.kind == NoteLineKind.TABLE }
        p.typeCell(table.key, 0, 0, TextChange(0, 0, "a1"))
        val last = p.lines.last().key
        p.cutStep()
        p.typeAtEnd(last, "end")
        val full = p.lines.map { Triple(it.kind, it.styled.text, it.checked) }
        assertTrue(p.canUndo)
        // The words typed after the table go first.
        p.undo()
        assertEquals("", p.lines.last().styled.text)
        // The cell, then the table.
        p.undo()
        assertEquals("", p.lines.first { it.kind == NoteLineKind.TABLE }.table[0][0].styled.text)
        p.undo()
        assertTrue(p.lines.none { it.kind == NoteLineKind.TABLE })
        // The tick, the checklist, the bold, the typing.
        p.undo()
        assertTrue(!p.lines[0].checked && p.lines[0].kind == NoteLineKind.TASK)
        p.undo()
        assertEquals(NoteLineKind.PARAGRAPH, p.lines[0].kind)
        p.undo()
        assertTrue(!p.lines[0].styled.allHave(0, 4, Mark.Bold))
        p.undo()
        assertEquals("", p.lines[0].styled.text)
        assertTrue(!p.canUndo && p.canRedo)
        repeat(7) { p.redo() }
        assertEquals(full, p.lines.map { Triple(it.kind, it.styled.text, it.checked) })
        assertTrue(p.canUndo && !p.canRedo)
        // A new change after Undo: nothing left to redo.
        p.undo()
        p.typeAtEnd(p.lines.last().key, "!")
        assertTrue(!p.canRedo)
    }

    /** A tag of the note's own goes from its list; one in the text leaves
     *  its word, and undo brings its # back. */
    @Test
    fun tagsArePutOnAndTakenOff() = page { p ->
        val k = p.lines.single().key
        p.typeAtEnd(k, "Buy #milk today")
        p.readTags()
        p.addTag("#Food")
        assertEquals(listOf("Food", "milk"), p.tags)
        assertTrue("home" in p.tagsOffered("") && "Food" !in p.tagsOffered(""))
        p.removeTag("milk")
        assertEquals("Buy milk today", p.lines.single().styled.text)
        assertEquals(listOf("Food"), p.tags)
        p.undo()
        p.readTags()
        assertEquals("Buy #milk today", p.lines.single().styled.text)
        assertEquals(listOf("Food", "milk"), p.tags)
        p.removeTag("Food")
        assertEquals(listOf("milk"), p.tags)
    }
}
