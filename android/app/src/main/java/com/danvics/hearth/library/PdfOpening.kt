package com.danvics.hearth.library

/**
 * How the app opens a PDF, from Files, the Library and Hearth's
 * /reader/<id> links alike: one seam, made once in app/HearthRoot.kt,
 * where it opens the native PDF screen (pdf/PdfScreen).
 */
fun interface PdfOpening {
    /** Opens the PDF [fileId] at [path], titled [title]. */
    fun open(fileId: Long, path: String, title: String)
}
