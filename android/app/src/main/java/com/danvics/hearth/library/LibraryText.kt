package com.danvics.hearth.library

import com.danvics.hearth.core.BookKind
import com.danvics.hearth.core.LibraryBook
import com.danvics.hearth.core.LibraryShelf

/** Which files the shelf shows: everything, the books (EPUBs) or the PDFs
 *  (the web's All, Books, PDFs). */
enum class KindFilter { All, Books, Pdfs }

/**
 * The shelf's words and choices, apart from Android so the JVM tests read
 * them as the screen shows them: the line under a title, and the files a
 * search, a kind and a shelf leave.
 */
object LibraryText {
    /** The words the line is made of, in the person's language
     *  (resources on the device, plain English in the tests). */
    interface Words {
        fun book(): String
        fun pdf(): String
        fun percent(p: Int): String
        fun highlights(n: Int): String

        /** A moment as "2 days ago" (Unix milliseconds). */
        fun ago(ms: Long): String
    }

    /**
     * The line under a title, as the web's shelf writes it: the kind, how
     * far read, when last read, the highlights ("Book · 40% · 2 days ago
     * · 3 highlights"). Parts with nothing to say are left out.
     */
    fun line(b: LibraryBook, w: Words): String = listOfNotNull(
        if (b.kind == BookKind.PDF) w.pdf() else w.book(),
        percentOf(b).takeIf { it > 0 }?.let(w::percent),
        b.readAtMs.takeIf { it > 0 }?.let(w::ago),
        b.marks.toInt().takeIf { it > 0 }?.let(w::highlights),
    ).joinToString(" · ")

    /** How far read, as a whole percent (0 to 100). */
    fun percentOf(b: LibraryBook): Int = b.percent.coerceIn(0.0, 100.0).toInt()

    /**
     * The files shown: of [kind], on [shelf] (null: any), and matching
     * every word of [query] in the title, the author, the file's name or
     * the name of a shelf it is on (any case, any accents).
     */
    fun shown(items: List<LibraryBook>, shelves: List<LibraryShelf>, query: String, kind: KindFilter, shelf: Long?): List<LibraryBook> {
        val words = fold(query).split(' ').filter { it.isNotEmpty() }
        val names = shelves.associate { it.id to it.name }
        return items.filter { b ->
            val kindOk = when (kind) {
                KindFilter.All -> true
                KindFilter.Books -> b.kind == BookKind.EPUB
                KindFilter.Pdfs -> b.kind == BookKind.PDF
            }
            kindOk && (shelf == null || shelf in b.shelves) && (words.isEmpty() || run {
                val hay = fold(listOf(b.title, b.author, b.name).plus(b.shelves.mapNotNull(names::get)).joinToString(" "))
                words.all { it in hay }
            })
        }
    }

    /** Lower case without accents, for matching typed words. */
    fun fold(s: String): String =
        java.text.Normalizer.normalize(s.lowercase(), java.text.Normalizer.Form.NFD).replace(MARKS, "")

    private val MARKS = Regex("\\p{Mn}+")
}
