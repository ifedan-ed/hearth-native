package com.danvics.hearth.notes

import com.danvics.hearth.core.InkDrawing
import com.danvics.hearth.core.InkPoint
import com.danvics.hearth.core.InkStroke
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The drawing's logic, as the web's strokes.test.ts holds it. */
class InkModelTest {
    private var n = 0
    private fun id() = "%012x".format(++n)

    /** A level stroke from x0 to x1 at y, a point every unit. */
    private fun line(x0: Int, x1: Int, y: Double = 10.0, id: String = id()) =
        InkStroke(id, "#1d1d1f", 3.0, false, (x0..x1).map { InkPoint(it.toDouble(), y, 0.5) })

    @Test
    fun theCuttingEraserLeavesTwoPieces() {
        val s = line(0, 100)
        val op = erasePart(listOf(s), listOf(50.0 to 0.0, 50.0 to 20.0), 5.0, ::id)
        assertEquals(listOf(s), op.remove)
        assertEquals(2, op.add.size)
        // The pieces end either side of the eraser's reach (its radius and
        // half the stroke's width), with new ids.
        assertTrue(op.add[0].points.last().x < 50 - 5)
        assertTrue(op.add[1].points.first().x > 50 + 5)
        assertTrue(op.add.none { it.id == s.id })
    }

    @Test
    fun theWholeEraserTakesWhatItTouches() {
        val a = line(0, 10, y = 0.0)
        val b = line(0, 10, y = 50.0)
        assertEquals(listOf(a), eraseWhole(listOf(a, b), listOf(5.0 to -2.0, 5.0 to 2.0), 2.0).remove)
    }

    @Test
    fun undoRedoAndWhatASaveSends() {
        val m = InkModel(InkDrawing(400.0, 200.0, emptyList()))
        val a = line(0, 10)
        m.apply(InkOp(add = listOf(a)))
        assertTrue(m.canUndo)
        m.undo()
        assertTrue(m.strokes.isEmpty())
        // Undone before a save: nothing to send for it.
        assertFalse(m.unsaved)
        m.redo()
        val (_, added, erased) = m.takeChanges()
        assertEquals(listOf(a.id), added)
        assertTrue(erased.isEmpty())
        // Erasing a saved stroke is told as erased.
        m.apply(InkOp(remove = listOf(a)))
        assertEquals(listOf(a.id), m.takeChanges().third)
    }

    @Test
    fun aSaveMergesOthersStrokesAndKeepsMineSince() {
        val m = InkModel(InkDrawing(400.0, 200.0, emptyList()))
        val mine = line(0, 10)
        m.apply(InkOp(add = listOf(mine)))
        val (_, added, _) = m.takeChanges()
        // Drawn while the save was on its way.
        val later = line(20, 30)
        m.apply(InkOp(add = listOf(later)))
        val theirs = line(40, 50)
        m.saved(InkDrawing(400.0, 260.0, listOf(mine, theirs)))
        assertEquals(listOf(mine.id, theirs.id, later.id), m.strokes.map { it.id })
        assertEquals(260.0, m.height, 0.0)
        assertEquals(listOf(mine.id), added)
        assertTrue(m.unsaved)
    }

    @Test
    fun aGestureIsOneUndoStep() {
        val m = InkModel(InkDrawing(400.0, 200.0, emptyList()))
        val s = line(0, 100)
        m.apply(InkOp(add = listOf(s)))
        var whole = InkOp()
        for (x in listOf(20.0, 60.0)) {
            val op = erasePart(m.strokes, listOf(x to 0.0, x to 20.0), 4.0, ::id)
            m.step(op)
            whole = whole.then(op)
        }
        m.endGesture(whole)
        assertEquals(3, m.strokes.size)
        m.undo()
        assertEquals(listOf(s.id), m.strokes.map { it.id })
    }

    @Test
    fun palmsAndPens() {
        assertTrue(mayDraw(pen = true, penDown = false, touches = 3, contactDp = 80f))
        assertFalse(mayDraw(pen = false, penDown = true, touches = 1, contactDp = 10f))
        assertFalse(mayDraw(pen = false, penDown = false, touches = 2, contactDp = 10f))
        assertFalse(mayDraw(pen = false, penDown = false, touches = 1, contactDp = PALM_DP))
        assertTrue(mayDraw(pen = false, penDown = false, touches = 1, contactDp = 14f))
        assertEquals(0.5, pressureOf(false, 0.9f), 0.0)
        assertEquals(0.51, pressureOf(true, 0.5f), 0.0)
        assertEquals(0.05, pressureOf(true, 0.01f), 0.0)
    }
}
