package com.danvics.hearth.files

import java.util.Locale

/**
 * A transfer's line under its name: its state and the bytes moved of all
 * (`Uploading · 12 MB / 84 MB`); the speed apart, shown small beside it.
 */
object TransferText {
    fun line(state: String, done: Long, size: Long, locale: Locale = Locale.getDefault()): String =
        listOfNotNull(
            state.ifEmpty { null },
            if (size > 0) "${EntryText.size(minOf(done, size), locale)} / ${EntryText.size(size, locale)}" else null,
        ).joinToString(" · ")

    /** A moving transfer's speed (`2.1 MB/s`); null until bytes move. */
    fun speed(perSecond: Long, locale: Locale = Locale.getDefault()): String? =
        if (perSecond > 0) "${EntryText.size(perSecond, locale)}/s" else null
}
