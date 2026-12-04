package com.danvics.hearth.files

import com.danvics.hearth.core.FileEntry

/** A file handed to the screen to show. */
sealed interface Opening {
    /** In Android's viewer for its type, from its copy at [local]. */
    data class View(val entry: FileEntry, val local: String) : Opening

    /** To another app, through the share sheet. */
    data class Send(val entry: FileEntry, val local: String) : Opening

    /** As Hearth's web screen at [next] (office documents, PDFs, books). */
    data class Web(val next: String, val title: String) : Opening
}

/** Files that open as Hearth's web screens, full screen in the app's
 *  frame: office documents in Hearth Office (to edit), Typst documents in
 *  Hearth's Typst editor, PDFs in Hearth's PDF
 *  app, books in its reader. */
enum class WebKind {
    Office, Typst, Pdf, Book;

    companion object {
        fun of(e: FileEntry): WebKind? = when {
            e.isDir -> null
            e.mime == "application/pdf" || e.name.endsWith(".pdf", true) -> Pdf
            e.mime == "application/epub+zip" || e.name.endsWith(".epub", true) -> Book
            e.name.substringAfterLast('.', "").lowercase() in OFFICE -> Office
            e.name.endsWith(".typ", true) -> Typst
            else -> null
        }

        /** Hearth's web address of a path in Files ("/files/all/Docs/a.typ"),
         *  each part encoded as the web's routeOf does (encodeURIComponent):
         *  Hearth's web opens a file's own address in its editor (a Typst
         *  document in the Typst editor: preview, editing with others,
         *  export to PDF). */
        fun filesRoute(path: String): String {
            val parts = path.split('/').filter { it.isNotEmpty() }.map { p ->
                java.net.URLEncoder.encode(p, "UTF-8").replace("+", "%20")
                    .replace("%21", "!").replace("%27", "'").replace("%28", "(").replace("%29", ")").replace("%7E", "~")
            }
            return "/files/all" + if (parts.isEmpty()) "" else "/" + parts.joinToString("/")
        }

        /** What Hearth Office edits: Word, Excel and PowerPoint, and their
         *  OpenDocument kinds (the web's office.ts list, its common part). */
        val OFFICE = setOf(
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
