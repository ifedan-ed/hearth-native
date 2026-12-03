package com.danvics.hearth

import android.content.ContentResolver
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.TransferInfo
import com.danvics.hearth.core.TransferState
import com.danvics.hearth.provider.HearthDocumentsProvider
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

/**
 * Hearth in Android's file picker, through ContentResolver as the picker
 * and the Files app call it: the root, a folder's documents, reading,
 * writing (and a write over a version changed elsewhere: a conflict),
 * creating, renaming, moving, deleting, searching.
 */
@RunWith(AndroidJUnit4::class)
class DocumentsProviderTest {
    private val ctx = InstrumentationRegistry.getInstrumentation().targetContext
    private val auth = HearthDocumentsProvider.authority(ctx)
    private val resolver: ContentResolver = ctx.contentResolver
    private lateinit var core: HearthInterface

    @Before fun signIn() {
        Device.resetStandin()
        core = Device.signedInDemo()
        runBlocking { core.refreshFolder("/") }
    }

    private fun doc(id: String): Uri = DocumentsContract.buildDocumentUri(auth, id)

    /** The documents of [dir], waiting for the provider's own listing on
     *  Hearth when the cache has none yet. */
    private fun children(dir: String): List<Pair<String, String>> {
        val uri = DocumentsContract.buildChildDocumentsUri(auth, dir)
        repeat(50) {
            resolver.query(uri, null, null, null, null)!!.use { c ->
                val out = ArrayList<Pair<String, String>>()
                while (c.moveToNext()) out += c.getString(c.getColumnIndexOrThrow(Document.COLUMN_DOCUMENT_ID)) to c.getString(c.getColumnIndexOrThrow(Document.COLUMN_MIME_TYPE))
                if (out.isNotEmpty() && !c.extras.getBoolean(DocumentsContract.EXTRA_LOADING)) return out
            }
            Thread.sleep(200)
        }
        error("no documents in $dir")
    }

    @Test
    fun rootListReadWriteCreateRenameMoveDelete() {
        resolver.query(DocumentsContract.buildRootsUri(auth), null, null, null, null)!!.use { c ->
            assertTrue(c.moveToFirst())
            assertEquals("/", c.getString(c.getColumnIndexOrThrow(DocumentsContract.Root.COLUMN_DOCUMENT_ID)))
        }
        val top = children("/")
        assertTrue(top.contains("/Documents" to Document.MIME_TYPE_DIR))
        assertTrue(top.any { it.first == "/Welcome.txt" })
        assertTrue(children("/Documents").any { it.first == "/Documents/Contract.pdf" && it.second == "application/pdf" })

        // Read: the stand-in's bytes.
        val bytes = resolver.openInputStream(doc("/Welcome.txt"))!!.use { it.readBytes() }
        assertEquals(1024, bytes.size)

        // Write: saved over Hearth's version (it is still the one read).
        var before = lastTransfer()
        resolver.openOutputStream(doc("/Welcome.txt"), "wt")!!.use { it.write("edited here".toByteArray()) }
        sendAll("/Welcome.txt", before, 11)
        runBlocking { core.refreshFolder("/") }
        assertEquals(11L, core.fileEntry("/Welcome.txt")!!.size)

        // A write over a version replaced elsewhere while it was open: a
        // conflict, never an overwrite.
        resolver.openOutputStream(doc("/Welcome.txt"), "wt")!!.use { out ->
            val theirs = File(core.stagingDir(), "theirs").apply { writeText("theirs") }
            before = lastTransfer()
            core.upload(theirs.path, true, "/", "Welcome.txt", true)
            sendAll("/Welcome.txt", before, 6)
            before = lastTransfer()
            out.write("mine".toByteArray())
        }
        sendAll("/Welcome.txt", before, 4)
        val t = core.transfers().last { it.remote == "/Welcome.txt" }
        assertEquals(TransferState.CONFLICT, t.state)
        assertEquals("changed", t.error)

        // Create a folder and a file, write it, rename, move, delete.
        val folder = DocumentsContract.createDocument(resolver, doc("/"), Document.MIME_TYPE_DIR, "From picker")!!
        assertEquals("/From picker", DocumentsContract.getDocumentId(folder))
        val file = DocumentsContract.createDocument(resolver, doc("/"), "text/plain", "picked.txt")!!
        before = lastTransfer()
        resolver.openOutputStream(file, "w")!!.use { it.write("hello".toByteArray()) }
        sendAll("/picked.txt", before, 5)
        val renamed = DocumentsContract.renameDocument(resolver, file, "renamed.txt")!!
        assertEquals("/renamed.txt", DocumentsContract.getDocumentId(renamed))
        val moved = DocumentsContract.moveDocument(resolver, renamed, doc("/"), folder)!!
        assertEquals("/From picker/renamed.txt", DocumentsContract.getDocumentId(moved))
        runBlocking { core.refreshFolder("/From picker") }
        assertEquals(5L, core.fileEntry("/From picker/renamed.txt")!!.size)
        assertTrue(DocumentsContract.deleteDocument(resolver, folder))
        runBlocking { core.refreshFolder("/") }
        assertEquals(null, core.fileEntry("/From picker"))

        // Search, from the device's names.
        val found = resolver.query(
            DocumentsContract.buildSearchDocumentsUri(auth, "hearth", "contr"), null,
            // As the Files app asks: the text in the query's arguments.
            android.os.Bundle().apply { putString(DocumentsContract.QUERY_ARG_DISPLAY_NAME, "contr") }, null,
        )!!.use { c ->
            generateSequence { if (c.moveToNext()) c.getString(c.getColumnIndexOrThrow(Document.COLUMN_DOCUMENT_ID)) else null }.toList()
        }
        assertEquals(listOf("/Documents/Contract.pdf"), found)
    }

    /** [remote]'s write of [size] bytes (a transfer newer than [after]),
     *  sent now as the worker would, and settled. By its size: creating a
     *  document queues its empty upload too, at a time of the provider's
     *  choosing (run 47030513182 sent that one and left the write). */
    private fun sendAll(remote: String, after: Long, size: Long): Unit = runBlocking<Unit> {
        // The write's close hands it to the core on the provider's own
        // thread, at a time of its choosing: a fixed sleep lost that race
        // on GitHub's slower tablet emulator (run 47018004982). Wait for
        // the provider's transfer to be queued, then for it to settle
        // (the app's own worker may be running it at the same time).
        val deadline = System.currentTimeMillis() + 10_000
        var mine: TransferInfo? = null
        while (mine == null && System.currentTimeMillis() < deadline) {
            mine = core.transfers().lastOrNull { it.remote == remote && it.id > after && it.size == size }
            if (mine == null) Thread.sleep(100)
        }
        val id = checkNotNull(mine) { "the provider queued nothing for $remote" }.id
        repeat(60) {
            core.runTransfers(60_000u, null)
            if (core.transfers().first { it.id == id }.state != TransferState.QUEUED) return@runBlocking
            Thread.sleep(250)
        }
        error("$remote's transfer never settled")
    }

    /** The newest transfer's id now: what a write's transfer comes after. */
    private fun lastTransfer(): Long = core.transfers().maxOfOrNull { it.id } ?: 0L
}
