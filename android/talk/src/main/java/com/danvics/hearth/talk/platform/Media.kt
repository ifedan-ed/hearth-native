package com.danvics.hearth.talk.platform

import android.Manifest
import android.content.ContentUris
import android.content.Context
import android.content.pm.PackageManager
import android.graphics.BitmapFactory
import android.net.Uri
import android.os.Build
import android.provider.MediaStore
import android.provider.OpenableColumns
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import com.danvics.hearth.talk.chat.PickedFile
import java.io.File

/**
 * The device's photos and files, for the attach sheet: the newest photos
 * (MediaStore, when the person let the app see them; Android 14's
 * "selected photos" too), and a chosen item copied into the app's cache
 * and measured, which is what the core seals and sends.
 */
object Media {
    /** How many photos the strip shows. */
    private const val RECENT = 24

    /** The permission that lets the app list photos on this Android. */
    val photosPermission: Array<String> = when {
        Build.VERSION.SDK_INT >= 34 -> arrayOf(Manifest.permission.READ_MEDIA_IMAGES, Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED)
        Build.VERSION.SDK_INT >= 33 -> arrayOf(Manifest.permission.READ_MEDIA_IMAGES)
        else -> arrayOf(Manifest.permission.READ_EXTERNAL_STORAGE)
    }

    /** Whether the app may list some photos. */
    fun maySeePhotos(context: Context): Boolean = photosPermission.any {
        ContextCompat.checkSelfPermission(context, it) == PackageManager.PERMISSION_GRANTED
    }

    /** The newest photos as content URIs, newest first; none without permission. */
    fun recent(context: Context): List<String> {
        if (!maySeePhotos(context)) return emptyList()
        val uri = MediaStore.Images.Media.EXTERNAL_CONTENT_URI
        val out = ArrayList<String>(RECENT)
        context.contentResolver.query(
            uri, arrayOf(MediaStore.Images.Media._ID), null, null, "${MediaStore.Images.Media.DATE_ADDED} DESC",
        )?.use { c ->
            while (c.moveToNext() && out.size < RECENT) out += ContentUris.withAppendedId(uri, c.getLong(0)).toString()
        }
        return out
    }

    /** A camera shot's file and the URI the camera writes it through. */
    fun cameraTarget(context: Context): Pair<File, Uri> {
        val f = File(context.cacheDir, "camera/${System.currentTimeMillis()}.jpg").also { it.parentFile?.mkdirs() }
        return f to FileProvider.getUriForFile(context, "${context.packageName}.camera", f)
    }

    /** A file already in the cache (a camera shot), measured. */
    fun picked(file: File, mime: String): PickedFile = measured(file.path, mime, file.name)

    /**
     * [uri] (a picked photo or file) copied into the cache and measured;
     * null when it cannot be read.
     */
    fun copy(context: Context, uri: Uri): PickedFile? {
        val resolver = context.contentResolver
        val mime = resolver.getType(uri) ?: "application/octet-stream"
        val name = resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
            if (c.moveToFirst()) c.getString(0) else null
        } ?: uri.lastPathSegment ?: "file"
        val out = File(context.cacheDir, "outgoing/${System.nanoTime()}-${name.replace('/', '_')}").also { it.parentFile?.mkdirs() }
        val ok = runCatching { resolver.openInputStream(uri)?.use { i -> out.outputStream().use { i.copyTo(it) } } }.getOrNull() != null
        return if (ok) measured(out.path, mime, name) else null
    }

    /** A picture's width and height, read from its header (0 for other files). */
    private fun measured(path: String, mime: String, name: String): PickedFile {
        if (!mime.startsWith("image/")) return PickedFile(path, mime, name, 0, 0)
        val o = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(path, o)
        return PickedFile(path, mime, name, o.outWidth.coerceAtLeast(0), o.outHeight.coerceAtLeast(0))
    }
}
