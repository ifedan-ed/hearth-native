package com.danvics.hearth.provider

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.provider.DocumentsContract

/**
 * Hearth in the system's Files app (DocumentsUI), through
 * [HearthDocumentsProvider]'s root: announced when someone signs in or
 * out, and opened from Home's card and Settings.
 */
object SystemFiles {
    /** Tells the Files app and the system's pickers that Hearth's root
     *  appeared or went (sign-in, sign-out): they list it at once. */
    fun announce(context: Context) = DocumentsNotify.roots(context)

    /** Opens the Files app on Hearth's root. False when no app on the
     *  device opens a documents root. */
    fun open(context: Context): Boolean {
        val root = DocumentsContract.buildRootUri(HearthDocumentsProvider.authority(context), HearthDocumentsProvider.ROOT_ID)
        val view = Intent(Intent.ACTION_VIEW)
            .setDataAndType(root, DocumentsContract.Root.MIME_TYPE_ITEM)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION)
        return try {
            context.startActivity(view)
            true
        } catch (e: ActivityNotFoundException) {
            false
        }
    }
}
