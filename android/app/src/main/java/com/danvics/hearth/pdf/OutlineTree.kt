package com.danvics.hearth.pdf

import java.text.Normalizer

/**
 * A PDF's contents (its outline) as a tree one can fold and filter, below
 * the sheet (OutlineSheet): the web's ui/outline/model.ts for Android. The
 * core hands the outline as entries in reading order with their depth;
 * this works out each entry's parent and the end of its subtree once, so
 * what is shown, what a filter keeps and the entry one is reading are each
 * one pass over arrays, however long the book. Pure Kotlin: its tests are
 * JVM tests (OutlineTreeTest).
 *
 * [pages] are from 0, null for an entry that goes elsewhere. A depth more
 * than one below the entry before is taken as one below it.
 */
class OutlineTree(titles: List<String>, depths: List<Int>, val pages: List<Int?>) {
    val titles: List<String> = titles.map { it.ifEmpty { "Untitled" } }
    val count = titles.size
    val depth = IntArray(count)
    /** Each entry's parent, -1 at the top. */
    val parent = IntArray(count)
    /** The index after each entry's last descendant. */
    val end = IntArray(count)

    init {
        val path = ArrayList<Int>()
        for (i in 0 until count) {
            val d = depths[i].coerceIn(0, path.size)
            while (path.size > d) end[path.removeAt(path.size - 1)] = i
            depth[i] = d
            parent[i] = path.lastOrNull() ?: -1
            path.add(i)
        }
        for (p in path) end[p] = count
    }

    fun hasKids(i: Int) = end[i] > i + 1

    /** Whether any entry has entries under it. */
    val nested: Boolean get() = (0 until count).any(::hasKids)

    /** The entries shown when those in [open] are expanded. */
    fun visible(open: Set<Int>): List<Int> {
        val out = ArrayList<Int>()
        var i = 0
        while (i < count) {
            out.add(i)
            i = if (hasKids(i) && i !in open) end[i] else i + 1
        }
        return out
    }

    /** What the sheet opens with: the top level expanded, the rest folded. */
    fun firstOpen(): Set<Int> = (0 until count).filter { depth[it] == 0 && hasKids(it) }.toSet()

    fun allOpen(): Set<Int> = (0 until count).filter(::hasKids).toSet()

    /** [open] with entry [i]'s ancestors expanded too. */
    fun withPath(open: Set<Int>, i: Int): Set<Int> {
        val s = open.toMutableSet()
        var p = parent[i]
        while (p >= 0) {
            s.add(p)
            p = parent[p]
        }
        return s
    }

    /** A filter's result: the entries to show (matches and their paths, in
     *  reading order) and each match's marked ranges of its title. */
    class Hits(val rows: List<Int>, val marks: Map<Int, List<IntRange>>) {
        val count get() = marks.size
    }

    private val folded = arrayOfNulls<Folded>(count)

    /** The entries whose title holds [query], case and accents ignored. */
    fun filter(query: String): Hits {
        val q = fold(query).text
        if (q.isEmpty()) return Hits(emptyList(), emptyMap())
        val marks = HashMap<Int, List<IntRange>>()
        val keep = BooleanArray(count)
        for (i in 0 until count) {
            val t = folded[i] ?: fold(titles[i]).also { folded[i] = it }
            var from = t.text.indexOf(q)
            if (from < 0) continue
            val ranges = ArrayList<IntRange>()
            while (from >= 0) {
                ranges.add(t.at[from] until t.to[from + q.length - 1])
                from = t.text.indexOf(q, from + q.length)
            }
            marks[i] = ranges
            keep[i] = true
        }
        for (i in count - 1 downTo 0) if (keep[i] && parent[i] >= 0) keep[parent[i]] = true
        return Hits((0 until count).filter { keep[it] }, marks)
    }

    /** The entry one is reading on [page] (from 0): of the entries whose
     *  page is known and not past it, the one furthest on; of several on
     *  the same page, the last. -1 when none is. */
    fun current(page: Int): Int {
        var best = -1
        var bestPage = Int.MIN_VALUE
        for (i in 0 until count) {
            val p = pages[i] ?: continue
            if (p <= page && p >= bestPage) {
                best = i
                bestPage = p
            }
        }
        return best
    }

    /** A title as matched (lower case, no accents, runs of space as one);
     *  [at] and [to] map each of its characters back to the title. */
    class Folded(val text: String, val at: IntArray, val to: IntArray)

    companion object {
        private val marks = Regex("\\p{M}+")

        fun fold(s: String): Folded {
            val text = StringBuilder()
            val at = ArrayList<Int>()
            val to = ArrayList<Int>()
            var space = true
            var i = 0
            while (i < s.length) {
                val cp = s.codePointAt(i)
                val w = Character.charCount(cp)
                if (Character.isWhitespace(cp)) {
                    if (!space) { text.append(' '); at.add(i); to.add(i + w) }
                    space = true
                } else {
                    val f = Normalizer.normalize(s.substring(i, i + w), Normalizer.Form.NFD).replace(marks, "").lowercase()
                    for (c in f) { text.append(c); at.add(i); to.add(i + w) }
                    space = false
                }
                i += w
            }
            if (text.endsWith(' ')) { text.setLength(text.length - 1); at.removeAt(at.size - 1); to.removeAt(to.size - 1) }
            return Folded(text.toString(), at.toIntArray(), to.toIntArray())
        }
    }
}
