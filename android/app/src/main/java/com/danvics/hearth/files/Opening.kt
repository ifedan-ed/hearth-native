package com.danvics.hearth.files

import com.danvics.hearth.core.FileEntry

/** A file handed to the screen to show. */
sealed interface Opening {
    /** In Android's viewer for its type, from its copy at [local]. */
    data class View(val entry: FileEntry, val local: String) : Opening

    /** To another app, through the share sheet. */
    data class Send(val entry: FileEntry, val local: String) : Opening

    /** As Hearth's web screen at [next] (office documents). */
    data class Web(val next: String, val title: String) : Opening

    /** A PDF, through the app's one way of opening PDFs (library/PdfOpening.kt). */
    data class Pdf(val entry: FileEntry) : Opening

    /** A book, in the native reader (reader/ReaderActivity.kt). */
    data class Book(val entry: FileEntry) : Opening
}

/** Files that open full screen in the app's frame: office documents in
 *  Hearth Office (to edit), PDFs through the PDF seam, books in the
 *  native reader. */
enum class WebKind {
    Office, Pdf, Book;

    companion object {
        fun of(e: FileEntry): WebKind? = when {
            e.isDir -> null
            e.mime == "application/pdf" || e.name.endsWith(".pdf", true) -> Pdf
            e.mime == "application/epub+zip" || e.name.endsWith(".epub", true) -> Book
            e.name.substringAfterLast('.', "").lowercase() in OFFICE -> Office
            else -> null
        }

        /** What Hearth Office edits: Word, Excel and PowerPoint, and their
         *  OpenDocument kinds (the web's office.ts list, its common part). */
        private val OFFICE = setOf(
            "docx", "docm", "dotx", "doc", "odt", "ott", "rtf",
            "xlsx", "xlsm", "xltx", "xls", "ods", "ots", "csv",
            "pptx", "pptm", "potx", "ppsx", "ppt", "odp", "otp",
        )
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
