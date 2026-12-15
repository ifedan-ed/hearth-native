package com.danvics.hearth.reader

import com.danvics.hearth.core.BookPlace
import com.danvics.hearth.core.ReaderBook

/**
 * Between Hearth's places and Readium's pages: Hearth counts chapters as
 * the book's spine (every item, linear or not), Readium its reading order
 * (the linear items only); the core gives each chapter its page in the
 * reading order. Apart from Readium, so the JVM tests read it.
 */
object BookPlaces {
    /** The chapter shown on the reading order's page [index]. */
    fun chapterAt(book: ReaderBook, index: Int): Long? =
        book.chapters.indexOfFirst { it.readingIndex?.toInt() == index }.takeIf { it >= 0 }?.toLong()

    /** The reading order's page of [chapter] (null: not in the reading
     *  order, a note outside it). */
    fun pageOf(book: ReaderBook, chapter: Long): Int? = book.chapters.getOrNull(chapter.toInt())?.readingIndex?.toInt()

    /** The chapter after [chapter] in the reading order, if any. */
    fun nextChapter(book: ReaderBook, chapter: Long): Long? {
        val page = pageOf(book, chapter) ?: return null
        return chapterAt(book, page + 1)
    }

    /** Where [place] opens: its page in the reading order, how far into
     *  it (0 to 1), and the first character shown when known. */
    data class Opening(val page: Int, val at: Double, val chapter: Long?, val offset: UInt?)

    fun opening(book: ReaderBook, place: BookPlace): Opening = when (place) {
        is BookPlace.Epub -> Opening(
            page = place.readingIndex?.toInt() ?: pageOf(book, place.chapter) ?: 0,
            at = place.at.coerceIn(0.0, 1.0),
            chapter = place.chapter,
            offset = place.offset,
        )
        else -> Opening(0, 0.0, null, null)
    }
}
