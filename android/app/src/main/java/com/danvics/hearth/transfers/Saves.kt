package com.danvics.hearth.transfers

import android.content.ContentValues
import android.content.Context
import android.os.Environment
import android.provider.MediaStore
import android.util.Log
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.TransferState
import java.io.File

/**
 * Downloads to the device's Downloads: the core fetches the file into the
 * staging folder (a "save" transfer, sent in the background like any
 * other), and once it is done it is copied into MediaStore's Downloads and
 * removed from staging. Which transfer goes where is kept in a small
 * preferences file, since it may finish in another run of the app.
 */
object Saves {
    private const val PREFS = "hearth-saves"

    /** Queues [path] (its [name] and [mime]) to be saved in Downloads. */
    fun save(context: Context, core: HearthInterface, path: String, name: String, mime: String) {
        val dest = place(File(core.stagingDir()))
        val id = core.downloadTo(path, dest.path)
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit()
            .putString(id.toString(), listOf(dest.path, name, mime).joinToString("\u0000")).commit()
        Work.transfers(context)
    }

    /**
     * Where a save waits in [staging] until it is copied to Downloads: a
     * file named by the clock alone. The file's own name comes from Hearth
     * (or whatever answers at the address typed in) and is no part of the
     * path, so a name like "../../x" cannot point outside the folder; it is
     * kept beside the transfer and given to MediaStore as the display name.
     */
    internal fun place(staging: File): File {
        val dir = File(staging, "save").apply { mkdirs() }
        return File(dir, System.nanoTime().toString())
    }

    /** Copies every finished save into Downloads; drops cancelled ones. */
    @Synchronized
    fun deliver(context: Context, core: HearthInterface) {
        val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        if (prefs.all.isEmpty()) return
        val states = core.transfers().associateBy { it.id.toString() }
        for ((id, v) in prefs.all) {
            val (local, name, mime) = (v as String).split('\u0000')
            val t = states[id]
            when (t?.state) {
                TransferState.DONE -> {
                    try {
                        copyToDownloads(context, File(local), name, mime)
                    } catch (e: Exception) {
                        Log.w("hearth.saves", "save $name", e)
                        continue
                    }
                    File(local).delete()
                    prefs.edit().remove(id).commit()
                }
                TransferState.QUEUED, TransferState.FAILED, TransferState.CONFLICT -> Unit
                // Cancelled, or gone from the list (finished long ago).
                else -> if (!File(local).exists()) prefs.edit().remove(id).commit()
            }
        }
    }

    private fun copyToDownloads(context: Context, file: File, name: String, mime: String) {
        val values = ContentValues().apply {
            put(MediaStore.Downloads.DISPLAY_NAME, name)
            put(MediaStore.Downloads.MIME_TYPE, mime.ifEmpty { "application/octet-stream" })
            put(MediaStore.Downloads.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS)
            put(MediaStore.Downloads.IS_PENDING, 1)
        }
        val resolver = context.contentResolver
        val uri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values) ?: error("no Downloads")
        resolver.openOutputStream(uri)!!.use { out -> file.inputStream().use { it.copyTo(out, 1 shl 20) } }
        values.clear()
        values.put(MediaStore.Downloads.IS_PENDING, 0)
        resolver.update(uri, values, null, null)
    }
}
