package com.danvics.hearth.files

import androidx.annotation.DrawableRes
import com.danvics.hearth.R
import com.danvics.hearth.core.FileEntry

/**
 * A row's icon, by its type: the web's groups (web/src/screens/files/
 * paths.ts), drawn with Fluent's icons (design/icons.json), each kind in
 * its own colour as OneDrive's lists show them (docs/design.md, "Lists").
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

    /**
     * The kind's colour as 0xAARRGGBB, light and dark (the dark one
     * lightened to read on #141414): documents blue, sheets green, slides
     * orange, PDFs red, pictures and videos purple, the rest null (the
     * muted text colour). Folders take the theme's folder blue.
     */
    fun colour(e: FileEntry, dark: Boolean): Long? {
        val pair = when (icon(e)) {
            R.drawable.ic_file_pdf -> 0xFFC50F1FL to 0xFFE37D80L
            R.drawable.ic_file_document -> 0xFF185ABDL to 0xFF6CA0F0L
            R.drawable.ic_file_sheet -> 0xFF107C41L to 0xFF54B054L
            R.drawable.ic_file_slides -> 0xFFC43E1CL to 0xFFF0906CL
            R.drawable.ic_file_image, R.drawable.ic_file_video -> 0xFF8764B8L to 0xFFB9A3DCL
            else -> return null
        }
        return if (dark) pair.second else pair.first
    }
}
