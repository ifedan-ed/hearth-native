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

    /** The last part of [name] as one plain file name ("File" for none);
     *  a long one keeps its end, where the kind is. */
    fun plain(name: String): String {
        val last = name.split('/', '\\').last().filterNot { it.isISOControl() }.trim().takeLast(LONGEST)
        return if (last.isEmpty() || last == "." || last == "..") "File" else last
    }
}
