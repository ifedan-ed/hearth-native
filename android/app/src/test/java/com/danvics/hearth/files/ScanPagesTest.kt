package com.danvics.hearth.files

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Scan's arrange grid: reorder, turn, crop, delete, add more. */
class ScanPagesTest {
    private fun names(p: ScanPages) = p.pages.map { it.file.name }

    @Test
    fun pagesMoveTurnCropAndGo() {
        val p = ScanPages(listOf(File("a.jpg"), File("b.jpg"), File("c.jpg")))
        p.move(2, 0)
        assertEquals(listOf("c.jpg", "a.jpg", "b.jpg"), names(p))
        // A move outside the pages does nothing.
        p.move(0, 9)
        assertEquals(listOf("c.jpg", "a.jpg", "b.jpg"), names(p))

        val a = p.pages[1].id
        assertFalse(p.pages[1].changed)
        p.turn(a)
        assertEquals(1, p.pages[1].turns)
        assertTrue(p.pages[1].changed)
        repeat(3) { p.turn(a) }
        assertEquals(0, p.pages[1].turns)
        assertFalse(p.pages[1].changed)

        p.delete(p.pages[0].id)
        assertEquals(listOf("a.jpg", "b.jpg"), names(p))
        p.add(listOf(File("d.jpg")))
        assertEquals(listOf("a.jpg", "b.jpg", "d.jpg"), names(p))
        // Ids stay unique through deletes and adds (the grid's keys).
        assertEquals(3, p.pages.map { it.id }.toSet().size)
        assertEquals(2, p.indexOf(p.pages[2].id))
    }

    @Test
    fun aCropTurnsWithItsPage() {
        val p = ScanPages(listOf(File("a.jpg")))
        val id = p.pages[0].id
        // The left half kept; a quarter turn clockwise makes it the top half.
        p.crop(id, Crop(0f, 0f, 0.5f, 1f))
        p.turn(id)
        assertEquals(Crop(0f, 0f, 1f, 0.5f), p.pages[0].crop)
        // Three more turns: back where it was.
        repeat(3) { p.turn(id) }
        assertEquals(Crop(0f, 0f, 0.5f, 1f), p.pages[0].crop)
    }

    @Test
    fun aCropStaysInsideThePage() {
        val c = Crop(-0.2f, 0.95f, 1.4f, 0.9f).clamped()
        assertEquals(0f, c.left)
        assertEquals(0.9f, c.top, 1e-6f)
        assertEquals(1f, c.right)
        assertEquals(1f, c.bottom, 1e-6f)
        assertTrue(Crop().whole)
        assertFalse(Crop(0.1f, 0f, 1f, 1f).whole)
    }
}
