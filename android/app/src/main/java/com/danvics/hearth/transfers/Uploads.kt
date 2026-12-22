package com.danvics.hearth.transfers

import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.share.ShareTarget
import java.io.File

/**
 * Files the person hands to Hearth (the camera, the photo picker, the
 * document picker, the share sheet): each is copied into the core's
 * staging folder (the picker's grant ends with the activity, the core's
 * upload outlives it) and queued as an upload the core owns and removes
 * when done.
 */
object Uploads {
    /** Queues [uris] for upload into [dir] as [names] (their own, by
     *  default), made distinct within the batch so two of one name never
     *  ask for the same file; answers the transfers' ids. */
    fun queue(
        context: Context,
        core: HearthInterface,
        uris: List<Uri>,
        dir: String,
        names: List<String> = uris.map { nameOf(context, it) },
    ): List<Long> = queueWith(context, core, uris, names) { staged, name -> core.upload(staged.path, true, dir, name, false) }

    /** Queues what the share sheet hands over into [dir] as new files:
     *  never over one there, a taken name becoming "Name (2).ext" with no
     *  conflict to settle (the core's upload_new). [wanted] turns false
     *  when the person closes the sheet while the files are still read:
     *  nothing is queued then. [queued] hears of each one handed over, so
     *  a try after a failure can leave those out. */
    fun queueShared(
        context: Context,
        core: HearthInterface,
        uris: List<Uri>,
        dir: String,
        names: List<String>,
        wanted: () -> Boolean,
        queued: () -> Unit,
    ): List<Long> = queueWith(context, core, uris, names, wanted) { staged, name ->
        core.uploadNew(staged.path, true, dir, name).also { queued() }
    }

    /** Each of [uris] copied into staging under its name (made distinct
     *  within the batch) and handed to [send]; the transfers' work
     *  started. */
    private fun queueWith(
        context: Context,
        core: HearthInterface,
        uris: List<Uri>,
        names: List<String>,
        wanted: () -> Boolean = { true },
        send: (File, String) -> Long,
    ): List<Long> {
        // Those handed over go, also when a later one could not be.
        var any = false
        try {
            return queueAll(uris, ShareTarget.distinct(names), { stage(core, it) }, wanted, { context.contentResolver.openInputStream(it) }) { file, name ->
                send(file, name).also { any = true }
            }
        } finally {
            if (any) Work.transfers(context)
        }
    }

    /**
     * Every source read into a file of its own first ([place]), then all
     * handed to [send]: one that cannot be read (a file another app gets
     * from the network, its connection lost) leaves nothing queued and
     * nothing in staging, so trying again never sends the others twice.
     * Throws an IOException that says so. No longer [wanted]: nothing.
     * When [send] itself fails, those before it stay queued and the rest
     * leave staging.
     */
    internal fun <T> queueAll(
        sources: List<T>,
        names: List<String>,
        place: (String) -> File,
        wanted: () -> Boolean,
        open: (T) -> java.io.InputStream?,
        send: (File, String) -> Long,
    ): List<Long> {
        val staged = mutableListOf<File>()
        for ((source, name) in sources.zip(names)) {
            if (!wanted()) break
            val file = place(name).also(staged::add)
            val problem = try {
                val input = open(source)
                input?.use { i -> file.outputStream().use { i.copyTo(it, 1 shl 20) } }
                if (input == null) java.io.IOException(name) else null
            } catch (e: java.io.IOException) {
                e
            } catch (e: SecurityException) {
                e
            }
            if (problem != null) {
                staged.forEach(File::delete)
                throw java.io.IOException("$name could not be read", problem)
            }
        }
        if (!wanted()) {
            staged.forEach(File::delete)
            return emptyList()
        }
        val ids = mutableListOf<Long>()
        try {
            for ((file, name) in staged.zip(names)) ids += send(file, name)
        } finally {
            staged.drop(ids.size).forEach(File::delete)
        }
        return ids
    }

    /** Queues a file already in staging (the camera's picture). */
    fun queueStaged(context: Context, core: HearthInterface, file: File, dir: String, name: String): Long =
        core.upload(file.path, true, dir, name, false).also { Work.transfers(context) }

    /**
     * Hands the core what was written to [draft] (a file in staging) as
     * an edit of [path]. The draft is deleted only once the core holds the
     * bytes in a file of its own (saveEdit). When the core cannot take
     * them as an edit of that file (it is no longer known on the device:
     * moved or deleted meanwhile), the draft itself is queued as a file of
     * that name in the same folder, never over one that is there (a taken
     * name is a conflict the person settles), and goes when it is sent.
     * Throws when that fails too: the draft then stays where it is.
     */
    fun saveDraft(core: HearthInterface, path: String, draft: File): Long =
        try {
            core.saveEdit(path, draft.path).also { draft.delete() }
        } catch (e: CoreException) {
            core.upload(draft.path, true, path.substringBeforeLast('/').ifEmpty { "/" }, path.substringAfterLast('/'), false)
        }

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
