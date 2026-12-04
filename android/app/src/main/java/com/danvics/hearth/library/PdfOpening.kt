package com.danvics.hearth.library

/**
 * How the app opens a PDF, from Files, the Library and Hearth's
 * /reader/<id> links alike: the one seam the native PDF reader takes
 * over when it lands (its implementation replaces [WebPdfOpening] in
 * app/HearthRoot.kt, the only place one is made).
 */
fun interface PdfOpening {
    /** Opens the PDF [fileId] at [path], titled [title]. */
    fun open(fileId: Long, path: String, title: String)
}

/** Today's way: Hearth's PDF app as a web screen over everything, as
 *  Files has always opened PDFs ([show] gets its web path and title). */
class WebPdfOpening(private val show: (next: String, title: String) -> Unit) : PdfOpening {
    override fun open(fileId: Long, path: String, title: String) = show("/pdf/$fileId", title)
}
