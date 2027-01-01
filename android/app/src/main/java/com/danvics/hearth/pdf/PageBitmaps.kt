package com.danvics.hearth.pdf

import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.pdf.PdfRenderer
import android.os.ParcelFileDescriptor
import android.util.Log
import com.danvics.hearth.core.PdfDocument
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.withContext
import java.io.File
import java.io.RandomAccessFile

/**
 * The pages as pictures, drawn by Android's PdfRenderer (faster on the
 * device than a renderer of our own, docs/plans/pdf-native.md section 3)
 * from the file the model shows, at the width they are shown at.
 *
 * PdfRenderer allows one page open at a time and is not safe across
 * threads, so every drawing runs on one thread of its own. Pictures are
 * kept by (version, page, width) in a cache (see [fit]); a new version
 * (an edit) opens the file again and the old pictures age out as the new
 * ones come.
 *
 * [limit] is the most the cache may ever hold, in bytes: the screen gives
 * an eighth of the device's memory (a picture's pixels live outside the
 * app's Java heap since Android 8, so the heap's size is no measure), or
 * on a low-memory device the base size.
 */
class PageBitmaps(
    private val limit: Long = BASE,
    private val annotatedPage: ((Int) -> ParcelFileDescriptor?)? = null,
) : AutoCloseable {
    @OptIn(ExperimentalCoroutinesApi::class)
    private val thread = Dispatchers.IO.limitedParallelism(1)
    private val cache = PageCache<String, Bitmap>(BASE) { it.byteCount.toLong() }
    private var file: File? = null
    private var version = -1
    private var fd: ParcelFileDescriptor? = null
    private var renderer: PdfRenderer? = null

    /** The cache's size now, in bytes. */
    val capacity: Long get() = cache.capacity

    /** Sizes the cache for pictures of [pageBytes] each: room for the page
     *  in view, the one behind and [LOOKAHEAD] ahead, within [BASE] and
     *  [limit]. A large tablet page (2560 px wide, about 34 MB) would not
     *  fit the base size even once, and no page could be drawn ahead. */
    fun fit(pageBytes: Long) {
        val want = ((LOOKAHEAD + 2) * pageBytes).coerceIn(BASE, maxOf(BASE, limit))
        if (want != capacity) cache.capacity = want
    }

    /** Gives memory back (Android running low, or the app hidden): every
     *  picture dropped but [page]'s, the one in view. */
    fun trimTo(page: Int) = trimPictures(cache, page)

    /** The picture of [page] of [file] at [version], [width] pixels wide,
     *  when drawn already: no waiting, for the first frame. */
    fun cached(version: Int, page: Int, width: Int): Bitmap? = cache.get(key(version, page, width))

    /** The picture of [page] of [file] at [version], [width] pixels wide;
     *  [ahead] for one drawn before its page is on screen, which is then
     *  sent to the GPU at once (see [draw]). */
    suspend fun page(file: File, version: Int, page: Int, width: Int, ahead: Boolean = false): Bitmap? {
        cached(version, page, width)?.let { return it }
        return withContext(thread) {
            cache.get(key(version, page, width)) ?: draw(file, version, page, width, ahead)?.also { cache.put(key(version, page, width), it) }
        }
    }

    /** Draws a page (on [thread]; locked with [close], which the screen
     *  calls from the main thread when it goes). */
    @Synchronized
    private fun draw(file: File, version: Int, page: Int, width: Int, ahead: Boolean): Bitmap? {
        if (width <= 0 || page < 0) return null
        // Android leaves stamps, ink and text boxes off the page. Only
        // when drawing a marked page, render a one-page display copy.
        // The regular bitmap cache covers both paths, including thumbnails.
        try {
            annotatedPage?.invoke(page)?.use { fd ->
                PdfRenderer(fd).use { r -> return render(r, 0, width, ahead) }
            }
        } catch (e: Exception) {
            // A comment the engine cannot draw must not hide the page.
            Log.w("PageBitmaps", "Could not draw the page's comments", e)
        }
        val r = rendererFor(file, version) ?: return null
        if (page >= r.pageCount) return null
        return render(r, page, width, ahead)
    }

    private fun render(r: PdfRenderer, page: Int, width: Int, ahead: Boolean): Bitmap {
        return r.openPage(page).use { p ->
            val height = (width.toLong() * p.height / p.width).toInt().coerceAtLeast(1)
            val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
            // Paper is white whatever the theme: PdfRenderer leaves it clear.
            bitmap.eraseColor(Color.WHITE)
            p.render(bitmap, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
            // A page drawn ahead is sent to the GPU now, not in the frame
            // that first shows it (a tablet page is about 34 MB; its upload
            // there cost a turn 22.8 ms on the test machine). Not a page on screen:
            // its frame uploads it anyway, and an upload queued here held
            // up the first page's frame (tablet first page 251 ms).
            if (ahead) bitmap.prepareToDraw()
            bitmap
        }
    }

    /** The renderer of [file] at [version], opened again after a change. */
    private fun rendererFor(file: File, version: Int): PdfRenderer? {
        if (version != this.version || file != this.file) {
            closeRenderer()
            this.file = file
            this.version = version
            renderer = runCatching {
                val d = ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY)
                fd = d
                PdfRenderer(d)
            }.getOrNull()
        }
        return renderer
    }

    private fun closeRenderer() {
        runCatching { renderer?.close() }
        runCatching { fd?.close() }
        renderer = null
        fd = null
    }

    @Synchronized
    override fun close() {
        cache.clear()
        closeRenderer()
    }

    private fun key(version: Int, page: Int, width: Int) = pageKey(version, page, width)
}

/** PdfRenderer requires a seekable descriptor. Unlink the private file
 *  before writing any bytes so the preview never has a name on disk. */
internal fun PdfDocument.annotatedPageDescriptor(page: Int, cacheDir: File): ParcelFileDescriptor? {
    val bytes = annotatedPage(page.toUInt()) ?: return null
    val file = File.createTempFile("pdf-page-", ".pdf", cacheDir)
    try {
        RandomAccessFile(file, "rw").use { output ->
            check(file.delete())
            output.write(bytes)
            output.seek(0)
            return ParcelFileDescriptor.dup(output.fd)
        }
    } finally {
        file.delete()
    }
}

/** A picture's key in the cache: (version, page, width). */
internal fun pageKey(version: Int, page: Int, width: Int) = "$version:$page:$width"

/** Drops every picture in [cache] but [page]'s (any version or width). */
internal fun <V : Any> trimPictures(cache: PageCache<String, V>, page: Int) =
    cache.trimTo { it.split(':').getOrNull(1)?.toIntOrNull() == page }

/** At most how many pages ahead of the one in view are drawn before they
 *  show (fewer when the cache cannot hold them: pagesAhead). */
const val LOOKAHEAD = 4

/** The cache's least size: an eighth of the app's Java heap. */
private val BASE: Long = Runtime.getRuntime().maxMemory() / 8

/**
 * How many pages ahead of the one in view to draw, given one page's
 * picture size and the cache's: the cache must hold the page in view, the
 * one behind and every page drawn ahead, or drawing ahead would push out
 * the page being read (or a neighbour) and the pictures would be drawn
 * again and again. Up to [most]; at least one, so turning onward is
 * always drawn ahead (a cache that cannot hold three pages is a heap too
 * small for the reader to be smooth anyway).
 */
fun pagesAhead(pageBytes: Long, capacity: Long, most: Int): Int {
    if (pageBytes <= 0) return most
    val held = (capacity / pageBytes).toInt()
    return (held - 2).coerceIn(1, most)
}
