package com.danvics.hearth.files

import androidx.annotation.DrawableRes
import com.danvics.hearth.R
import com.danvics.hearth.core.FileEntry

/**
 * A row's icon, by its type: the web's groups (web/src/screens/files/
 * paths.ts) and its Material Design Icons.
 */
object FileKind {
    @DrawableRes
    fun icon(e: FileEntry): Int {
        if (e.isDir) return R.drawable.ic_folder
        val m = e.mime
        return when {
            m == "application/pdf" -> R.drawable.ic_file_pdf
            m.startsWith("image/") -> R.drawable.ic_file_image
            m.startsWith("video/") -> R.drawable.ic_file_video
            m.startsWith("audio/") -> R.drawable.ic_file_music
            m.contains("spreadsheet") || m.contains("excel") || m == "text/csv" -> R.drawable.ic_file_sheet
            m.contains("presentation") || m.contains("powerpoint") -> R.drawable.ic_file_slides
            m.contains("wordprocessing") || m.contains("msword") || m.contains("opendocument.text") -> R.drawable.ic_file_document
            m == "application/zip" || m.contains("compressed") || m.contains("tar") -> R.drawable.ic_file_archive
            else -> R.drawable.ic_file
        }
    }
}
