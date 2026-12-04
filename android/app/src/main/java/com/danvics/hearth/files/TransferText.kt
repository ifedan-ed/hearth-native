package com.danvics.hearth.files

import java.util.Locale

/**
 * A transfer's line under its name: its state, the bytes moved of all,
 * and its speed while it moves (`Uploading · 12 MB / 84 MB · 2.1 MB/s`).
 */
object TransferText {
    fun line(state: String, done: Long, size: Long, perSecond: Long, locale: Locale = Locale.getDefault()): String =
        listOfNotNull(
            state.ifEmpty { null },
            if (size > 0) "${EntryText.size(minOf(done, size), locale)} / ${EntryText.size(size, locale)}" else null,
            if (perSecond > 0) "${EntryText.size(perSecond, locale)}/s" else null,
        ).joinToString(" · ")
}
