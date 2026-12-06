package com.danvics.hearth.files

import com.danvics.hearth.StandIn
import com.danvics.hearth.core.OfficeKind
import com.danvics.hearth.core.OfficeTemplate
import com.danvics.hearth.testCore
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** New's documents and handed-over ones: the names shown, what is taken
 *  from other apps, and the core's calls against the stand-in. */
class OfficeDocsTest {
    @get:Rule val tmp = TemporaryFolder()

    @Test
    fun theNameShownCarriesTheFormatsOrTheTemplatesExtension() {
        assertEquals("Budget.xlsx", OfficeDocs.fileName(OfficeKind.SPREADSHEET, "ooxml", " Budget ", "Spreadsheet", null))
        assertEquals("Document.odt", OfficeDocs.fileName(OfficeKind.DOCUMENT, "odf", "  ", "Document", null))
        val letter = OfficeTemplate(7, OfficeKind.DOCUMENT, "Letter", "dotx")
        assertEquals("To Ada.dotx", OfficeDocs.fileName(OfficeKind.DOCUMENT, "ooxml", "To Ada", "Document", letter))
    }

    @Test
    fun typstNamesFollowTheChoiceUntilTypedAndOpenAtTheirOwnAddress() {
        val (blank, letter) = TypstChoice.ALL.take(2)
        assertEquals("Letter", TypstChoice.nameAfter("Document", letter))
        assertEquals("To Ada", TypstChoice.nameAfter("To Ada", letter))
        assertEquals("Essay.typ", TypstChoice.fileName(" Essay.TYP ", blank))
        assertEquals("Document.typ", TypstChoice.fileName(" ", blank))
        assertEquals("/typst/9", WebKind.path(entry("/Docs/Essay one.typ", 9)))
        assertEquals("/typst/9?edit=1", WebKind.madePath(entry("/Docs/Essay one.typ", 9)))
        assertEquals("/office/5", WebKind.madePath(entry("/Plan.docx", 5)))
    }

    @Test
    fun aFolderReadsAsEveryFolderOnTheWay() {
        assertEquals("Documents › Projects › 2026 › Quarterly reports", OfficeDocs.where("/Documents/Projects/2026/Quarterly reports"))
        assertEquals("Documents", OfficeDocs.where("/Documents"))
    }

    @Test
    fun onlyOfficeDocumentsAreTaken() {
        assertTrue(OfficeDocs.accepts("Minutes.DOCX", null))
        assertTrue(OfficeDocs.accepts(null, "application/vnd.oasis.opendocument.spreadsheet"))
        assertTrue(OfficeDocs.accepts(null, "application/vnd.ms-word.document.macroenabled.12"))
        assertTrue(OfficeDocs.accepts(null, "application/vnd.ms-excel.sheet.macroEnabled.12"))
        assertTrue(OfficeDocs.accepts("deck.pptx", "application/octet-stream"))
        assertFalse(OfficeDocs.accepts("photo.jpg", "image/jpeg"))
        assertFalse(OfficeDocs.accepts(null, null))
        // Every MIME type the manifest names is one Office edits.
        assertTrue(OfficeDocs.MIMES.all { OfficeDocs.accepts(null, it) })
    }

    @Test
    fun newAndHandedOverDocumentsThroughTheCore() = runBlocking {
        StandIn().use { s ->
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            assertTrue(core.account()!!.office.enabled)
            val made = core.officeNew("/Documents", OfficeKind.DOCUMENT, "Plan", null)
            assertEquals("/Documents/Plan.docx", made.path)
            assertEquals(WebKind.Office, WebKind.of(made))
            val staged = java.io.File(core.stagingDir()).apply { mkdirs() }.resolve("x-Plan.docx").apply { writeText("plan") }
            val brought = core.officeImport(staged.path, "/Documents", "Plan.docx")
            assertEquals("Plan (2).docx", brought.name)
            val typ = core.typstNew("/Documents", "Essay", com.danvics.hearth.core.TypstTemplate.REPORT)
            assertEquals("/Documents/Essay.typ", typ.path)
            assertEquals(WebKind.Typst, WebKind.of(typ))
        }
    }
}

/** A file at `path` with id `id`, for the web addresses above. */
private fun entry(path: String, id: Long) = com.danvics.hearth.core.FileEntry(
    id = id, path = path, parent = path.substringBeforeLast('/').ifEmpty { "/" }, name = path.substringAfterLast('/'),
    isDir = false, size = 0, mtimeMs = 0, etag = "", mime = "", favourite = false, shared = "", hasPreview = false, perms = 31,
    onDevice = com.danvics.hearth.core.OnDevice.NO,
)
