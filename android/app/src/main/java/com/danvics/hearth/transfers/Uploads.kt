package com.danvics.hearth.transfers

import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import com.danvics.hearth.core.HearthInterface
import java.io.File

/**
 * Files the person hands to Hearth (the camera, the photo picker, the
 * document picker, the share sheet): each is copied into the core's
 * staging folder (the picker's grant ends with the activity, the core's
 * upload outlives it) and queued as an upload the core owns and removes
 * when done.
 */
object Uploads {
    /** Queues [uris] for upload into [dir]; answers the transfers' ids. */
    fun queue(context: Context, core: HearthInterface, uris: List<Uri>, dir: String): List<Long> {
        val ids = uris.map { uri ->
            val name = nameOf(context, uri)
            val staged = stage(core, name)
            context.contentResolver.openInputStream(uri)!!.use { input -> staged.outputStream().use { input.copyTo(it, 1 shl 20) } }
            core.upload(staged.path, true, dir, name, false)
        }
        if (ids.isNotEmpty()) Work.transfers(context)
        return ids
    }

    /** Queues a file already in staging (the camera's picture). */
    fun queueStaged(context: Context, core: HearthInterface, file: File, dir: String, name: String): Long =
        core.upload(file.path, true, dir, name, false).also { Work.transfers(context) }

    /** A new file in staging for [name]. */
    fun stage(core: HearthInterface, name: String): File {
        val dir = File(core.stagingDir()).apply { mkdirs() }
        return File(dir, "${System.nanoTime()}-${name.replace('/', '_')}")
    }

    /** The name the picker gives [uri], or its last path part. */
    fun nameOf(context: Context, uri: Uri): String {
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
            if (c.moveToFirst() && !c.isNull(0)) return c.getString(0)
        }
        return uri.lastPathSegment?.substringAfterLast('/')?.ifEmpty { null } ?: "file"
    }
}
