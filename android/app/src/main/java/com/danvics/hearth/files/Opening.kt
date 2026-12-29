package com.danvics.hearth.files

import com.danvics.hearth.core.FileEntry

/** A file handed to the screen to show. */
sealed interface Opening {
    /** In Android's viewer for its type, from its copy at [local]. */
    data class View(val entry: FileEntry, val local: String) : Opening

    /** To another app, through the share sheet. */
    data class Send(val entry: FileEntry, val local: String) : Opening

    /** As Hearth's web screen at [next] (office and Typst documents). */
    data class Web(val next: String, val title: String) : Opening

    /** A PDF, through the app's one way of opening PDFs
     *  (library/PdfOpening.kt): the native PDF screen (pdf/PdfScreen). */
    data class Pdf(val entry: FileEntry) : Opening

    /** A book, in the native reader (reader/ReaderActivity.kt). */
    data class Book(val entry: FileEntry) : Opening

    /** An SVG drawing, in the app's own picture viewer (SvgViewer.kt),
     *  from its copy at [local]: Android's photo viewers cannot draw SVG
     *  and showed a broken picture. */
    data class Svg(val entry: FileEntry, val local: String) : Opening

    /** A text or Markdown file, in the app's own viewer (TextViewer.kt),
     *  from its copy at [local]: phones have no app of their own for
     *  plain text (a chooser of browsers) and none at all for Markdown.
     *  [editing]: open in its editor (a file made by New text file). */
    data class Text(val entry: FileEntry, val local: String, val editing: Boolean = false) : Opening

    companion object {
        /** Whether [e] is Markdown (by its type or its name). */
        fun isMarkdown(e: FileEntry): Boolean =
            !e.isDir && (e.mime == "text/markdown" || e.name.substringAfterLast('.', "").lowercase() in setOf("md", "markdown"))

        /** Whether [e] is text the viewer shows: plain text and Markdown
         *  by type, and the plain-text kinds Hearth gives another type or
         *  none (by name). Not HTML (a page is for a browser), not CSV
         *  (Office opens it as a sheet). */
        fun isText(e: FileEntry): Boolean = !e.isDir && (
            isMarkdown(e) || e.mime == "text/plain" ||
                e.name.substringAfterLast('.', "").lowercase() in TEXT
            )

        /** Whether the viewer may also edit [e]: any text it shows
         *  (Markdown as its source), in one's files and with the right to
         *  change it. */
        fun isEditableText(e: FileEntry): Boolean = isText(e) && e.path.isNotEmpty() && e.perms and 2L != 0L

        /** Names' endings read as plain text whatever type Hearth gave. */
        private val TEXT = setOf("txt", "text", "log", "json", "xml", "yaml", "yml", "toml", "ini", "conf", "cfg")

        /** Whether [e] is an SVG drawing (by its type, or its name when
         *  Hearth named no type). Not .svgz: compressed, an image tag
         *  cannot read it from the device's copy. */
        fun isSvg(e: FileEntry): Boolean =
            !e.isDir && (e.mime == "image/svg+xml" || e.name.endsWith(".svg", ignoreCase = true))
    }
}

/** Files that open full screen in the app's frame: office documents in
 *  Hearth Office (to edit) and Typst documents in Hearth's Typst editor,
 *  as web screens; PDFs on the native PDF screen; books in the native
 *  reader. */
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

        /** Where Hearth's web opens the file, when it does: each kind at
         *  its own address by the file's id (a Typst document in the Typst
         *  editor: preview, editing with others, export to PDF). */
        fun path(e: FileEntry): String? = when (of(e)) {
            Office -> "/office/${e.id}"
            Typst -> "/typst/${e.id}"
            Pdf -> "/pdf/${e.id}"
            Book -> "/reader/${e.id}"
            null -> null
        }

        /** Where a document just made opens: path, and a Typst one
         *  straight in its editor (?edit=1) rather than on its pages. */
        fun madePath(e: FileEntry): String? = path(e)?.let { if (of(e) == Typst) "$it?edit=1" else it }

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

    /** Hands the core [draft] (a file in staging) as an edit of [path]
     *  and sends it. */
    fun saveEdit(path: String, draft: java.io.File)

    /** Nothing: the JVM tests. */
    object None : FilesPlatform {
        override fun saveToDownloads(e: FileEntry) = Unit
        override fun upload(uris: List<android.net.Uri>, dir: String) = Unit
        override fun uploadStaged(file: java.io.File, dir: String, name: String) = Unit
        override fun catchUp() = Unit
        override fun saveEdit(path: String, draft: java.io.File) = Unit
    }
}
