package com.danvics.hearth.talk.platform

import java.io.File

/**
 * Where a chat's file is copied for the app that views it: cache/opened,
 * which the file provider hands out. The file's name is the sender's own
 * words, so it is never joined into a path as sent: "../../files/x" named
 * a place among the app's own files.
 */
object OpenedFiles {
    /** Long enough to know a file by, short enough for any file system
     *  (255 bytes, up to three for each of these). */
    private const val LONGEST = 80

    /** The copy's place for a file the sender called [name]: always
     *  directly in [cache]/opened. */
    fun place(cache: File, name: String): File {
        val folder = File(cache, "opened")
        val out = File(folder, plain(name))
        // Whatever plain() let through, nothing is written elsewhere.
        check(out.canonicalFile.parentFile == folder.canonicalFile) { "a file name that leaves its folder" }
        return out
    }

    /**
     * The name and type a file goes to another app under. [kept] is the
     * core's own copy's name, whose ending the core chose: `.txt` for a
     * page or an SVG drawing, which then goes out as text whatever its
     * sender called it (the receiving app asks the type of the name's
     * ending too); the first bytes' ending for a file sent without a type,
     * looked up with [typeOf].
     */
    fun handedOut(name: String, mime: String, kept: String, typeOf: (String) -> String?): Pair<String, String> {
        val ending = kept.substringAfterLast('.', "").lowercase()
        val asked = name.ifEmpty { kept }
        if (ending == "txt" && !(name.endsWith(".txt", ignoreCase = true) && mime.startsWith("text/plain"))) {
            return (if (asked.endsWith(".txt", ignoreCase = true)) asked else "$asked.txt") to "text/plain"
        }
        val said = mime.isNotEmpty() && mime != "application/octet-stream"
        val named = if ('.' in asked || ending.isEmpty()) asked else "$asked.$ending"
        return named to if (said) mime else typeOf(ending) ?: "*/*"
    }

    /** The last part of [name] as one plain file name ("File" for none);
     *  a long one keeps its end, where the kind is. */
    fun plain(name: String): String {
        val last = name.split('/', '\\').last().filterNot { it.isISOControl() }.trim().takeLast(LONGEST)
        return if (last.isEmpty() || last == "." || last == "..") "File" else last
    }
}
