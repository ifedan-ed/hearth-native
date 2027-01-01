package com.danvics.hearth.share

import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter

/**
 * The share sheet's two destinations (Maintainer, 2026-12-10): Files, where
 * shared photos and files are uploaded into a folder picked, and Note,
 * where words, links and pictures become a page in Quick Notes. What is
 * decided here (which one a share starts on, the names the files keep)
 * is apart from the screens, for the JVM tests.
 */
enum class ShareDestination { FILES, NOTE }

/** What one shared stream is, by its type. */
enum class SharedKind { PICTURE, MOVIE, FILE }

object ShareTarget {
    /** Files when anything shared is a file (a photo, a film, a
     *  document); Note for words and links alone. */
    fun destination(streams: Int): ShareDestination = if (streams > 0) ShareDestination.FILES else ShareDestination.NOTE

    /** Whether the share sheet takes a stream: what another app offers
     *  through a provider of its own ([owner], the provider's app; null
     *  when Android does not name it), or a file of the person's on Hearth
     *  ([documents]: shared from Android's Files app), whose name they see
     *  and whose place they pick before anything is sent. A file address,
     *  or another provider of Hearth's ([own]), would be read with Hearth's
     *  own rights, and so let another app name the files Hearth keeps to
     *  itself. */
    fun takes(scheme: String?, owner: String?, own: String, documents: Boolean): Boolean =
        scheme == "content" && (owner != own || documents)

    /** A stream's kind from its MIME type (or none). */
    fun kind(mime: String?): SharedKind = when {
        mime == null -> SharedKind.FILE
        mime.startsWith("image/") -> SharedKind.PICTURE
        mime.startsWith("video/") -> SharedKind.MOVIE
        else -> SharedKind.FILE
    }

    /** "Photo 2026-12-10 14.03.22.jpg": the kind and the local time, for
     *  a stream that has no name of its own, as scans are named. */
    fun dated(kind: SharedKind, ext: String?, at: Instant, zone: ZoneId = ZoneId.systemDefault()): String {
        val word = when (kind) {
            SharedKind.PICTURE -> "Photo"
            SharedKind.MOVIE -> "Video"
            SharedKind.FILE -> "File"
        }
        val stamp = DateTimeFormatter.ofPattern("yyyy-MM-dd HH.mm.ss").withZone(zone).format(at)
        return if (ext.isNullOrEmpty()) "$word $stamp" else "$word $stamp.$ext"
    }

    /** The names of one share made distinct, in order: a name met again
     *  becomes "Name (2).ext", "Name (3).ext" (Hearth's rule for a taken
     *  name), so two items of one share never ask for the same file. */
    fun distinct(names: List<String>): List<String> {
        val taken = HashSet<String>()
        return names.map { name ->
            var candidate = name
            var n = 2
            while (!taken.add(candidate.lowercase())) {
                candidate = numbered(name, n++)
            }
            candidate
        }
    }

    /** "Name (n).ext". */
    private fun numbered(name: String, n: Int): String {
        val dot = name.lastIndexOf('.')
        return if (dot <= 0) "$name ($n)" else "${name.substring(0, dot)} ($n)${name.substring(dot)}"
    }
}
