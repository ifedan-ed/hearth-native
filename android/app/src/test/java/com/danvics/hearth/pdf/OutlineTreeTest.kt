package com.danvics.hearth.pdf

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * The PDF contents' tree (OutlineTree): parents and subtrees from depths,
 * what shows with the top level expanded, the filter (case and accents
 * ignored, with the path to each match and the words' places), the entry
 * one is reading, and a book of thousands of entries quickly.
 */
class OutlineTreeTest {
    // Preface; Anatomy > The heart > (Valves, Chambers), The lungs; Index.
    private val small = OutlineTree(
        listOf("Preface", "Anatomy", "The heart", "Valves", "Chambers", "The lungs", "Index"),
        listOf(0, 0, 1, 2, 2, 1, 0),
        listOf(0, 2, 2, 3, 5, 8, null),
    )

    @Test fun parentsAndSubtrees() {
        assertEquals(listOf(-1, -1, 1, 2, 2, 1, -1), small.parent.toList())
        assertEquals(listOf(1, 6, 5, 4, 5, 6, 7), small.end.toList())
        assertTrue(small.nested)
    }

    @Test fun opensWithTheTopLevelExpanded() {
        assertEquals(listOf("Preface", "Anatomy", "The heart", "The lungs", "Index"), small.visible(small.firstOpen()).map { small.titles[it] })
        assertEquals(3, small.visible(emptySet()).size)
        assertEquals(7, small.visible(small.allOpen()).size)
        assertEquals(setOf(1, 2), small.withPath(emptySet(), 3))
    }

    @Test fun aSkippedLevelHangsUnderTheEntryBefore() {
        val t = OutlineTree(listOf("A", "B", "C"), listOf(0, 3, 1), listOf(0, 1, 2))
        assertEquals(listOf(0, 1, 1), t.depth.toList())
        assertEquals(listOf(-1, 0, 0), t.parent.toList())
    }

    @Test fun filtersIgnoringCaseAndAccents() {
        val t = OutlineTree(listOf("Éléments de Géométrie", "Algebra", "GEOMETRIE appliquée", "Théorème"), listOf(0, 0, 0, 1), listOf(0, 1, 2, 3))
        val h = t.filter("géomé")
        assertEquals(listOf(0, 2), h.rows)
        assertEquals("Géomé", t.titles[0].substring(h.marks[0]!![0]))
        assertEquals("GEOME", t.titles[2].substring(h.marks[2]!![0]))
        // A decomposed accent is the same letter.
        assertEquals(1, t.filter("appliquée").count)
        val deep = t.filter("THEOREME")
        assertEquals(listOf(2, 3), deep.rows)
        assertEquals(1, deep.count)
        assertTrue(t.filter("zzz").rows.isEmpty())
        assertTrue(t.filter("   ").rows.isEmpty())
        assertEquals(2, small.filter("e").marks[2]!!.size)
        assertEquals(1, small.filter("  the   HEART ").count)
    }

    @Test fun theEntryBeingRead() {
        assertEquals(0, small.current(0))
        assertEquals(0, small.current(1))
        // Two entries on page 2: the later, more particular one.
        assertEquals(2, small.current(2))
        assertEquals(3, small.current(4))
        assertEquals(5, small.current(100))
        assertEquals(-1, OutlineTree(listOf("A"), listOf(0), listOf(5)).current(2))
    }

    @Test fun thousandsOfEntriesQuickly() {
        val titles = ArrayList<String>(); val depths = ArrayList<Int>(); val pages = ArrayList<Int?>()
        for (p in 1..10) {
            titles.add("Part $p"); depths.add(0); pages.add(titles.size - 1)
            for (c in 1..20) {
                titles.add("Chapter $p.$c"); depths.add(1); pages.add(titles.size - 1)
                for (s in 1..50) { titles.add("Section $p.$c.$s"); depths.add(2); pages.add(titles.size - 1) }
            }
        }
        val start = System.nanoTime()
        val t = OutlineTree(titles, depths, pages)
        assertEquals(10_210, t.count)
        assertEquals(210, t.visible(t.firstOpen()).size)
        assertEquals(11, t.filter("section 7.13.4").count)
        repeat(20) { t.filter("section ${it % 10}.1") }
        assertEquals(5000, t.current(5000))
        // Generous for a loaded test machine.
        assertTrue((System.nanoTime() - start) / 1_000_000 < 3000)
    }
}
