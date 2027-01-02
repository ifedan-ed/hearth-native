package com.danvics.hearth.talk.platform

import android.content.Context
import android.graphics.BitmapFactory
import android.net.Uri
import android.provider.OpenableColumns
import androidx.core.content.FileProvider
import com.danvics.hearth.talk.chat.PickedFile
import java.io.File

/**
 * The attach sheet's items as the core sends them: a camera shot's
 * target, and a photo or file the system's pickers handed over (the
 * photo picker, PickVisualMedia, needs no photo permission, so Talk holds
 * none and never lists the device's photos) or another app shared
 * (Shares) copied into the app's cache
 * and measured, which is what the core seals and sends.
 */
object Media {

    /** A camera shot's file and the URI the camera writes it through. */
    fun cameraTarget(context: Context): Pair<File, Uri> {
        val f = File(context.cacheDir, "camera/${System.currentTimeMillis()}.jpg").also { it.parentFile?.mkdirs() }
        return f to FileProvider.getUriForFile(context, "${context.packageName}.camera", f)
    }

    /** A file already in the cache (a camera shot), measured. */
    fun picked(file: File, mime: String): PickedFile = measured(file.path, mime, file.name)

    /**
     * [uri] (a picked photo or file) copied into the cache and measured;
     * null when it cannot be read (the app that gave it may refuse, or fail,
     * at any of the questions).
     */
    fun copy(context: Context, uri: Uri): PickedFile? = runCatching {
        val resolver = context.contentResolver
        val mime = resolver.getType(uri) ?: "application/octet-stream"
        val name = resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
            if (c.moveToFirst()) c.getString(0) else null
        } ?: uri.lastPathSegment ?: "file"
        val out = File(context.cacheDir, "outgoing/${System.nanoTime()}-${name.replace('/', '_')}").also { it.parentFile?.mkdirs() }
        val ok = runCatching { resolver.openInputStream(uri)?.use { i -> out.outputStream().use { i.copyTo(it) } } }.getOrNull() != null
        if (!ok) out.delete()
        if (ok) measured(out.path, mime, name) else null
    }.getOrNull()

    /** A picture's width and height, read from its header (0 for other files). */
    private fun measured(path: String, mime: String, name: String): PickedFile {
        if (!mime.startsWith("image/")) return PickedFile(path, mime, name, 0, 0)
        val o = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(path, o)
        return PickedFile(path, mime, name, o.outWidth.coerceAtLeast(0), o.outHeight.coerceAtLeast(0))
    }
}
