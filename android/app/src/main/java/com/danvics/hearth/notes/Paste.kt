package com.danvics.hearth.notes

import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Context
import android.net.Uri
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.content.TransferableContent
import androidx.compose.foundation.content.contentReceiver
import androidx.compose.foundation.text.contextmenu.builder.item
import androidx.compose.foundation.text.contextmenu.modifier.appendTextContextMenuComponents
import androidx.compose.ui.Modifier

/**
 * What a paste brings: the clipboard's text and, when the app it was
 * copied in wrote one, its HTML; or files alone (a picture copied whole).
 * The core reads the text and the HTML into the note's formatting as the
 * web reads a paste (`notesReadPaste`: a table or Markdown by Hearth's
 * reader, formatted HTML by the web editor's rules), the same as on
 * iPhone; nothing is decided here.
 */
data class Clip(val text: String, val html: String, val files: List<Uri>) {
    val hasWords: Boolean get() = text.isNotEmpty() || html.isNotEmpty()

    companion object {
        /** The clip's items as one [Clip]: their texts on lines of their
         *  own, the first HTML, the items that are files. */
        fun of(data: ClipData): Clip {
            val items = (0 until data.itemCount).map(data::getItemAt)
            return Clip(
                text = items.mapNotNull { it.text?.toString() }.joinToString("\n"),
                html = items.firstNotNullOfOrNull { it.htmlText }.orEmpty(),
                files = items.mapNotNull { it.uri },
            )
        }
    }
}

/** The menu key of "Paste as plain text" (the menu tells its items apart by key). */
private data object PastePlainKey

/**
 * Paste in a text field of a note. The field's own Paste (the menu's, a
 * keyboard's Ctrl+V) hands the clipboard to [onPaste] with `plain` false
 * instead of typing its text; the menu gains "Paste as plain text"
 * ([plainLabel]), which hands it over with `plain` true. Content dragged
 * in, and a clip with neither words nor files, is left to the field.
 */
@OptIn(ExperimentalFoundationApi::class)
fun Modifier.pasteInNote(context: Context, plainLabel: String, onPaste: (clip: Clip, plain: Boolean) -> Unit): Modifier =
    contentReceiver { content ->
        if (content.source == TransferableContent.Source.DragAndDrop) return@contentReceiver content
        val clip = Clip.of(content.clipEntry.clipData)
        if (!clip.hasWords && clip.files.isEmpty()) return@contentReceiver content
        onPaste(clip, false)
        null
    }.appendTextContextMenuComponents {
        val board = context.getSystemService(ClipboardManager::class.java)
        // Asked of the clip's description alone: reading the clip itself
        // would show the system's "pasted from" notice with every menu.
        val words = board.primaryClipDescription?.let {
            it.hasMimeType(ClipDescription.MIMETYPE_TEXT_PLAIN) || it.hasMimeType(ClipDescription.MIMETYPE_TEXT_HTML)
        } == true
        if (words) {
            separator()
            item(key = PastePlainKey, label = plainLabel) {
                board.primaryClip?.let { onPaste(Clip.of(it), true) }
                close()
            }
        }
    }
