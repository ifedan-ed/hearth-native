package com.danvics.hearth

import android.content.ContentResolver
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.core.HearthInterface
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
        resolver.openOutputStream(doc("/Welcome.txt"), "wt")!!.use { it.write("edited here".toByteArray()) }
        sendAll()
        runBlocking { core.refreshFolder("/") }
        assertEquals(11L, core.fileEntry("/Welcome.txt")!!.size)

        // A write over a version replaced elsewhere while it was open: a
        // conflict, never an overwrite.
        resolver.openOutputStream(doc("/Welcome.txt"), "wt")!!.use { out ->
            val theirs = File(core.stagingDir(), "theirs").apply { writeText("theirs") }
            core.upload(theirs.path, true, "/", "Welcome.txt", true)
            sendAll()
            out.write("mine".toByteArray())
        }
        sendAll()
        val t = core.transfers().last { it.remote == "/Welcome.txt" }
        assertEquals(TransferState.CONFLICT, t.state)
        assertEquals("changed", t.error)

        // Create a folder and a file, write it, rename, move, delete.
        val folder = DocumentsContract.createDocument(resolver, doc("/"), Document.MIME_TYPE_DIR, "From picker")!!
        assertEquals("/From picker", DocumentsContract.getDocumentId(folder))
        val file = DocumentsContract.createDocument(resolver, doc("/"), "text/plain", "picked.txt")!!
        resolver.openOutputStream(file, "w")!!.use { it.write("hello".toByteArray()) }
        sendAll()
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

    /** The queued transfers, sent now (the worker would). */
    private fun sendAll() = runBlocking {
        // The write's close hands it to the core on the provider's thread.
        Thread.sleep(500)
        core.runTransfers(60_000u, null)
    }
}
