package com.danvics.hearth.files

import com.danvics.hearth.core.FileEntry

/** A file handed to the screen to show. */
sealed interface Opening {
    /** In Android's viewer for its type, from its copy at [local]. */
    data class View(val entry: FileEntry, val local: String) : Opening

    /** To another app, through the share sheet. */
    data class Send(val entry: FileEntry, val local: String) : Opening

    /** As Hearth's web screen at [next] (PDFs, books). */
    data class Web(val next: String, val title: String) : Opening
}

/** Files that open as Hearth's web screens until their native viewers
 *  come (plan N3): PDFs in Hearth's PDF app, books in its reader. */
enum class WebKind {
    Pdf, Book;

    companion object {
        fun of(e: FileEntry): WebKind? = when {
            e.isDir -> null
            e.mime == "application/pdf" || e.name.endsWith(".pdf", true) -> Pdf
            e.mime == "application/epub+zip" || e.name.endsWith(".epub", true) -> Book
            else -> null
        }
    }
}

/** What Files needs from Android itself. */
interface FilesPlatform {
    /** Queues a copy for the device's Downloads. */
    fun saveToDownloads(e: FileEntry)

    /** Copies picked files into staging and queues their uploads to [dir]. */
    fun upload(uris: List<android.net.Uri>, dir: String)

    /** Queues a file already in staging. */
    fun uploadStaged(file: java.io.File, dir: String, name: String)

    /** Starts catching up in the background (a pin's files). */
    fun catchUp()

    /** Nothing: the JVM tests. */
    object None : FilesPlatform {
        override fun saveToDownloads(e: FileEntry) = Unit
        override fun upload(uris: List<android.net.Uri>, dir: String) = Unit
        override fun uploadStaged(file: java.io.File, dir: String, name: String) = Unit
        override fun catchUp() = Unit
    }
}
