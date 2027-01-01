package com.danvics.hearth.provider

import com.danvics.hearth.platform.Diagnostics
import android.content.Context
import android.content.res.AssetFileDescriptor
import android.database.Cursor
import android.database.MatrixCursor
import android.graphics.Point
import android.os.Bundle
import android.os.CancellationSignal
import android.os.Handler
import android.os.HandlerThread
import android.os.Looper
import android.os.ParcelFileDescriptor
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import android.provider.DocumentsContract.Root
import android.provider.DocumentsProvider
import android.util.Log
import android.webkit.MimeTypeMap
import android.widget.Toast
import com.danvics.hearth.R
import com.danvics.hearth.app.CoreServices
import com.danvics.hearth.app.HearthApplication
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.files.FolderRows
import com.danvics.hearth.core.FileEntry
import com.danvics.hearth.transfers.Uploads
import com.danvics.hearth.transfers.Work
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import java.io.File
import java.io.FileNotFoundException
import java.util.concurrent.ConcurrentHashMap

/**
 * Hearth in Android's file picker and Files app (the Storage Access
 * Framework). Documents are the person's paths (`/Docs/a.pdf`; the root
 * is `/`), read from the core's offline store, so the picker shows what
 * the device has at once and offline; each folder shown is listed again
 * on Hearth in the background, and its cursor is told when the rows
 * change (the core's folder_changed, [DocumentsNotify]).
 *
 * Reading a file opens its copy on the device, fetched when it has none
 * that is current (cancelled with the picker's signal). Writing goes to a
 * copy of it whose close hands the bytes to the core's saveEdit: they
 * replace Hearth's file only if it is still the version they started from
 * (the core's ETag condition), a conflict otherwise, settled on the
 * transfers screen.
 */
class HearthDocumentsProvider : DocumentsProvider() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    /** Folders being listed on Hearth now, so a query does not list twice. */
    private val refreshing = ConcurrentHashMap.newKeySet<String>()
    /** When each folder was last listed by the provider. */
    private val listedAt = ConcurrentHashMap<String, Long>()
    /** The folders a picker asked for last, newest last: while Hearth is in
     *  front (side by side with the picker), the core lists them again on
     *  Hearth's changes and its folder_changed reaches notifyChange. */
    private val asked = ArrayDeque<String>()
    private val writes by lazy { Handler(HandlerThread("hearth-documents-writes").apply { start() }.looper) }

    override fun onCreate(): Boolean = true

    private fun services(): CoreServices? = (context!!.applicationContext as HearthApplication).current()

    /** The core when someone is signed in; no roots otherwise. */
    private fun core() = services()?.takeIf { it.signedIn() }?.hearth ?: throw FileNotFoundException("signed out")

    override fun queryRoots(projection: Array<out String>?): Cursor {
        val c = MatrixCursor(projection ?: ROOT_COLUMNS)
        c.setNotificationUri(context!!.contentResolver, DocumentsContract.buildRootsUri(authority(context!!)))
        val s = services() ?: return c
        if (!s.signedIn()) return c
        val account = s.hearth.account() ?: return c
        c.newRow().apply {
            add(Root.COLUMN_ROOT_ID, ROOT_ID)
            add(Root.COLUMN_DOCUMENT_ID, "/")
            add(Root.COLUMN_TITLE, context!!.getString(R.string.app_name))
            add(Root.COLUMN_SUMMARY, account.displayName.ifEmpty { account.username })
            add(Root.COLUMN_ICON, R.mipmap.ic_launcher)
            add(Root.COLUMN_FLAGS, Root.FLAG_SUPPORTS_CREATE or Root.FLAG_SUPPORTS_SEARCH or Root.FLAG_SUPPORTS_IS_CHILD)
        }
        return c
    }

    override fun queryDocument(documentId: String, projection: Array<out String>?): Cursor {
        val c = MatrixCursor(projection ?: DOC_COLUMNS)
        if (documentId == "/") {
            c.newRow().apply {
                add(Document.COLUMN_DOCUMENT_ID, "/")
                add(Document.COLUMN_DISPLAY_NAME, context!!.getString(R.string.app_name))
                add(Document.COLUMN_MIME_TYPE, Document.MIME_TYPE_DIR)
                add(Document.COLUMN_FLAGS, Document.FLAG_DIR_SUPPORTS_CREATE)
                add(Document.COLUMN_SIZE, null)
                add(Document.COLUMN_LAST_MODIFIED, null)
            }
            return c
        }
        val e = core().fileEntry(documentId) ?: throw FileNotFoundException(documentId)
        row(c, e)
        return c
    }

    override fun queryChildDocuments(parentDocumentId: String, projection: Array<out String>?, sortOrder: String?): Cursor {
        val core = core()
        val c = MatrixCursor(projection ?: DOC_COLUMNS)
        val n = core.folderCount(parentDocumentId)
        var offset = 0uL
        while (offset < n) {
            core.folderPage(parentDocumentId, FolderRows.BY_NAME, offset, PAGE).forEach { row(c, it) }
            offset += PAGE
        }
        c.setNotificationUri(context!!.contentResolver, DocumentsContract.buildChildDocumentsUri(authority(context!!), parentDocumentId))
        // Listed again on Hearth when not lately; the cursor says it is
        // loading only while the folder was never listed (the rows of a
        // listed folder are good to show, and change notices follow).
        val started = refresh(parentDocumentId)
        watch(parentDocumentId)
        c.extras = Bundle().apply { putBoolean(DocumentsContract.EXTRA_LOADING, started && !core.folderListed(parentDocumentId)) }
        return c
    }

    /** Tells the core the folders pickers asked for lately ([WATCHED] of
     *  them), so they follow Hearth's changes. */
    private fun watch(dir: String) {
        val folders = synchronized(asked) {
            asked.remove(dir)
            asked.addLast(dir)
            while (asked.size > WATCHED) asked.removeFirst()
            asked.toList()
        }
        services()?.hearth?.filesWatch(WATCH_OWNER, folders)
    }

    /** Lists [dir] on Hearth in the background, unless it was in the last
     *  [AGAIN_MS] or is being listed; the core's folder_changed tells the
     *  cursor's observers (and the end of a listing always does). Answers
     *  whether a listing is under way. */
    private fun refresh(dir: String): Boolean {
        val now = System.currentTimeMillis()
        if ((listedAt[dir] ?: 0L) > now - AGAIN_MS) return dir in refreshing
        if (!refreshing.add(dir)) return true
        listedAt[dir] = now
        scope.launch {
            try {
                services()?.hearth?.refreshFolder(dir)
            } catch (e: CoreException) {
                Log.i(TAG, "refresh $dir: ${e.javaClass.simpleName}")
                Diagnostics.record(context!!, "files app", "refresh", e)
            } finally {
                refreshing.remove(dir)
                DocumentsNotify.folder(context!!, dir)
            }
        }
        return true
    }

    /** Android 10 and later ask with arguments (the Files app's search
     *  box fills the display name). */
    override fun querySearchDocuments(rootId: String, projection: Array<out String>?, queryArgs: Bundle): Cursor =
        querySearchDocuments(rootId, queryArgs.getString(DocumentsContract.QUERY_ARG_DISPLAY_NAME).orEmpty(), projection)

    override fun querySearchDocuments(rootId: String, query: String, projection: Array<out String>?): Cursor {
        val c = MatrixCursor(projection ?: DOC_COLUMNS)
        core().searchHere(query, FolderRows.BY_NAME, 100u).forEach { row(c, it) }
        return c
    }

    override fun isChildDocument(parentDocumentId: String, documentId: String): Boolean =
        parentDocumentId == "/" || documentId.startsWith("$parentDocumentId/")

    override fun openDocument(documentId: String, mode: String, signal: CancellationSignal?): ParcelFileDescriptor {
        val core = core()
        val opened = try {
            runBlocking(Dispatchers.IO) {
                // The picker's cancel ends the fetch (the core's future is
                // dropped with the coroutine).
                val fetch = async { core.openFile(documentId) }
                signal?.setOnCancelListener { fetch.cancel() }
                fetch.await()
            }
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw android.os.OperationCanceledException()
        } catch (e: CoreException) {
            // A new, empty file (created a moment ago) has no bytes to fetch.
            if (mode.contains('w') && core.fileEntry(documentId)?.size == 0L) null else throw FileNotFoundException(e.javaClass.simpleName)
        }
        val pfdMode = ParcelFileDescriptor.parseMode(mode)
        if (!mode.contains('w')) {
            return ParcelFileDescriptor.open(File(opened!!.local), pfdMode)
        }
        // Writes go to a copy in staging; its close sends them.
        val draft = Uploads.stage(core, documentId.substringAfterLast('/'))
        if (opened != null && !mode.contains('t')) File(opened.local).copyTo(draft, overwrite = true) else draft.createNewFile()
        return ParcelFileDescriptor.open(draft, pfdMode, writes) { e ->
            if (e != null) {
                // The writer gave up: nothing to save.
                draft.delete()
            } else {
                try {
                    Uploads.saveDraft(core, documentId, draft)
                    Work.transfers(context!!)
                } catch (x: CoreException) {
                    // The core took nothing: what was written stays in staging.
                    // The app that wrote has closed the file and can no longer
                    // be told, so the person is.
                    Log.w(TAG, "save $documentId: kept at ${draft.path}", x)
                    notSaved(documentId.substringAfterLast('/'))
                }
            }
        }
    }

    /** Says that [name] was not saved, over whatever app is in front. */
    private fun notSaved(name: String) {
        val context = context!!
        Handler(Looper.getMainLooper()).post {
            Toast.makeText(context, context.getString(R.string.not_saved) + ": " + name, Toast.LENGTH_LONG).show()
        }
    }

    override fun openDocumentThumbnail(documentId: String, sizeHint: Point, signal: CancellationSignal?): AssetFileDescriptor {
        val px = maxOf(sizeHint.x, sizeHint.y).coerceIn(64, 512).toUInt()
        val file = runBlocking(Dispatchers.IO) {
            try {
                core().thumbnail(documentId, px)
            } catch (e: CoreException) {
                null
            }
        } ?: throw FileNotFoundException("no thumbnail")
        val pfd = ParcelFileDescriptor.open(File(file), ParcelFileDescriptor.MODE_READ_ONLY)
        return AssetFileDescriptor(pfd, 0, AssetFileDescriptor.UNKNOWN_LENGTH)
    }

    override fun createDocument(parentDocumentId: String, mimeType: String, displayName: String): String {
        val core = core()
        return runBlocking(Dispatchers.IO) {
            try {
                if (mimeType == Document.MIME_TYPE_DIR) {
                    core.makeFolder(parentDocumentId, displayName).path
                } else {
                    // An empty file on Hearth now, so the picker can open it
                    // for writing: the upload is sent at once.
                    val empty = Uploads.stage(core, displayName).apply { createNewFile() }
                    val id = core.upload(empty.path, true, parentDocumentId, displayName, false)
                    core.runTransfers(30_000u, listOf(id))
                    core.refreshFolder(parentDocumentId)
                    val path = (if (parentDocumentId == "/") "" else parentDocumentId) + "/" + displayName
                    core.fileEntry(path)?.path ?: run {
                        // The app is told it was not made: the empty file
                        // does not turn up later.
                        core.cancelTransfer(id)
                        throw FileNotFoundException("not created")
                    }
                }
            } catch (e: CoreException) {
                Diagnostics.record(context!!, "files app", "create", e)
                throw FileNotFoundException(e.message)
            }
        }
    }

    override fun renameDocument(documentId: String, displayName: String): String {
        call { core().rename(documentId, displayName) }
        return documentId.substringBeforeLast('/', "").ifEmpty { "" } + "/" + displayName
    }

    override fun deleteDocument(documentId: String) = call { core().delete(documentId) }

    override fun removeDocument(documentId: String, parentDocumentId: String) = deleteDocument(documentId)

    override fun moveDocument(sourceDocumentId: String, sourceParentDocumentId: String, targetParentDocumentId: String): String {
        call { core().moveInto(sourceDocumentId, targetParentDocumentId) }
        return (if (targetParentDocumentId == "/") "" else targetParentDocumentId) + "/" + sourceDocumentId.substringAfterLast('/')
    }

    override fun getDocumentType(documentId: String): String =
        if (documentId == "/") Document.MIME_TYPE_DIR else core().fileEntry(documentId)?.let(::mimeOf) ?: throw FileNotFoundException(documentId)

    private fun call(block: suspend () -> Unit) = runBlocking(Dispatchers.IO) {
        try {
            block()
        } catch (e: CoreException) {
            throw FileNotFoundException(e.message)
        }
    }

    private fun row(c: MatrixCursor, e: FileEntry) {
        val write = e.perms and 2L != 0L
        val create = e.perms and 4L != 0L
        val delete = e.perms and 8L != 0L
        var flags = 0
        if (e.isDir && create) flags = flags or Document.FLAG_DIR_SUPPORTS_CREATE
        if (!e.isDir && write) flags = flags or Document.FLAG_SUPPORTS_WRITE
        if (delete) flags = flags or Document.FLAG_SUPPORTS_DELETE or Document.FLAG_SUPPORTS_RENAME or Document.FLAG_SUPPORTS_MOVE or Document.FLAG_SUPPORTS_REMOVE
        if (e.hasPreview) flags = flags or Document.FLAG_SUPPORTS_THUMBNAIL
        c.newRow().apply {
            add(Document.COLUMN_DOCUMENT_ID, e.path)
            add(Document.COLUMN_DISPLAY_NAME, e.name)
            add(Document.COLUMN_MIME_TYPE, mimeOf(e))
            add(Document.COLUMN_FLAGS, flags)
            add(Document.COLUMN_SIZE, if (e.isDir) null else e.size)
            add(Document.COLUMN_LAST_MODIFIED, e.mtimeMs)
        }
    }

    companion object {
        private const val TAG = "hearth.documents"
        const val ROOT_ID = "hearth"
        /** A folder shown again within this is not listed again. */
        private const val AGAIN_MS = 15_000L
        /** The provider's name for its folders, to the core. */
        private const val WATCH_OWNER = "provider"
        /** How many of the folders pickers asked for are kept current. */
        private const val WATCHED = 4
        private val PAGE = 500uL
        private val ROOT_COLUMNS = arrayOf(Root.COLUMN_ROOT_ID, Root.COLUMN_DOCUMENT_ID, Root.COLUMN_TITLE, Root.COLUMN_SUMMARY, Root.COLUMN_ICON, Root.COLUMN_FLAGS)
        private val DOC_COLUMNS = arrayOf(Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_MIME_TYPE, Document.COLUMN_FLAGS, Document.COLUMN_SIZE, Document.COLUMN_LAST_MODIFIED)

        /** The provider's authority (the manifest's). */
        fun authority(context: Context) = context.packageName + ".documents"

        /** A type Android's viewers know: Hearth's, or one from the name. */
        fun mimeOf(e: FileEntry): String = when {
            e.isDir -> Document.MIME_TYPE_DIR
            e.mime.isNotEmpty() && e.mime != "application/octet-stream" -> e.mime
            else -> MimeTypeMap.getSingleton().getMimeTypeFromExtension(e.name.substringAfterLast('.', "").lowercase()) ?: "application/octet-stream"
        }
    }
}

/** Tells the documents' observers that a folder's rows changed. */
object DocumentsNotify {
    fun folder(context: Context, path: String) {
        val auth = HearthDocumentsProvider.authority(context)
        context.contentResolver.notifyChange(DocumentsContract.buildChildDocumentsUri(auth, path), null)
    }

    /** The roots changed (signed in or out). */
    fun roots(context: Context) {
        context.contentResolver.notifyChange(DocumentsContract.buildRootsUri(HearthDocumentsProvider.authority(context)), null)
    }
}
