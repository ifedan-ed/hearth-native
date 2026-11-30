package com.danvics.hearth.links

import android.app.Activity
import android.content.Intent
import android.net.Uri

/**
 * The files a picker returned for a page's file input. A picker asked
 * for several (EXTRA_ALLOW_MULTIPLE, as Mail's attachments are) answers
 * in the intent's clip data, often even for one file, and leaves its data
 * empty; WebChromeClient.FileChooserParams.parseResult reads the data
 * only, so the page would get nothing. Both are read here; a picker
 * closed without a choice answers with no files.
 */
internal fun chosenFiles(resultCode: Int, data: Intent?): Array<Uri> {
    if (resultCode != Activity.RESULT_OK || data == null) return emptyArray()
    val clip = data.clipData
    if (clip != null && clip.itemCount > 0) {
        return (0 until clip.itemCount).mapNotNull { clip.getItemAt(it).uri }.toTypedArray()
    }
    return data.data?.let { arrayOf(it) } ?: emptyArray()
}
