package com.danvics.hearth.pdf

import com.danvics.hearth.MainRule
import com.danvics.hearth.StandIn
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.PdfFieldInput
import com.danvics.hearth.core.PdfFormMark
import com.danvics.hearth.core.PdfPoint
import com.danvics.hearth.core.PdfRect
import com.danvics.hearth.core.PdfShape
import com.danvics.hearth.core.SignPlace
import com.danvics.hearth.core.SignWith
import com.danvics.hearth.core.SignatureRole
import com.danvics.hearth.core.SignatureSource
import com.danvics.hearth.testCore
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.net.URL

/**
 * The PDF screen's model over the real core, against the stand-in: open,
 * the outline and the form's order, annotate (pen, shape, text box,
 * eraser), undo and redo, fill a field, save through the conditional
 * upload, and the web side reads what the app made; then sign; a form
 * locked against changes filled and signed in its signature field, its
 * refusals said before anything is sent.
 */
class PdfModelTest {
    @get:Rule val main = MainRule()
    @get:Rule val tmp = TemporaryFolder()

    private suspend fun until(ok: suspend () -> Boolean) = withTimeout(20_000) {
        while (!ok()) delay(50)
    }

    private suspend fun <T> onMain(block: () -> T): T = withContext(Dispatchers.Main) { block() }

    /** What the web would read from the stored PDF (the stand-in's check). */
    private fun webSide(s: StandIn, path: String) = URL("${s.origin}/standin/pdf?path=${path.replace(" ", "%20")}").readText()

    /** A field can lose its bar to another tool or stay open during a
     *  background save. A cleared value must survive both transitions. */
    @Test
    fun draftsAndPrintedBoxes() = runBlocking {
        StandIn().use { s ->
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            core.refreshFolder("/Documents")
            val entry = core.fileEntry(FORM)!!
            val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
            val m = onMain { PdfModel(core, entry, tmp.newFolder("cache"), {}, scope).also { it.open() } }
            until { onMain { m.phase } == PdfModel.Phase.Ready }
            withContext(Dispatchers.Main) {
                m.goToField(0)
                m.editFieldText("Ada!")
                m.editFieldText("Ada")
                m.useTool(Tool.Tick)
                assertEquals(null, m.field)
                m.markBox(0, PdfPoint(120.0, 100.0), PdfFormMark.TICK)
                m.markBox(0, PdfPoint(180.0, 100.0), PdfFormMark.CROSS)
                m.markBox(0, PdfPoint(240.0, 100.0), PdfFormMark.DOT)
                m.erase(0, PdfPoint(240.0, 100.0))
                m.settle()
                m.goToField(0)
                assertEquals("Ada", m.fieldText)
                m.editFieldText("")
            }
            val upload = withContext(Dispatchers.Main) { m.save() }
            core.runTransfers(30_000u, listOf(requireNotNull(upload)))
            val web = webSide(s, FORM)
            assertFalse(web, web.contains("Ada"))
            assertEquals(web, 2, Regex("\"kind\":\"Stamp\"").findAll(web).count())
            onMain {
                assertEquals("", m.fieldText)
                assertTrue(m.fieldOrder[0].value.firstOrNull().isNullOrEmpty())
                m.close()
            }
        }
    }

    /** Close directly from an active text field. Even after the local
     *  write succeeds, the queue can fail and must take the same bytes. */
    @Test
    fun closeWaitsForConsentAndForTheUploadQueue() = runBlocking {
        StandIn().use { s ->
            val real = testCore(s.origin, tmp.root)
            real.signIn("demo", "demo")
            real.refreshFolder("/Documents")
            val entry = real.fileEntry(FORM)!!
            val file = tmp.newFile("signed.pdf")
            file.writeBytes(URL("${s.origin}/standin/signed-form.pdf").readBytes())
            var calls = 0
            val core = object : HearthInterface by real {
                override suspend fun openFile(path: String) = real.openFile(path).copy(local = file.path)
                override fun saveEdit(path: String, local: String): Long {
                    if (++calls <= 2) throw CoreException.Offline()
                    return real.saveEdit(path, local)
                }
            }
            val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
            val m = onMain { PdfModel(core, entry, tmp.newFolder("cache"), {}, scope).also { it.open() } }
            until { onMain { m.phase } == PdfModel.Phase.Ready }
            withContext(Dispatchers.Main) {
                m.goToField(0)
                m.editFieldText("Discard")
                assertEquals(PdfModel.Close.Stay, m.saveForClose())
                assertTrue(m.askSignatures)
                m.declineSignatures()
                assertEquals("", m.fieldText)
                m.editFieldText("Ada")
                assertEquals(PdfModel.Close.Stay, m.saveForClose())
                assertTrue(m.askSignatures)
                assertEquals(0, calls)
                assertEquals("Ada", m.fieldText)
                m.agreeSignaturesMayBreak()
                assertEquals(PdfModel.Close.Failed, m.saveForClose())
                val first = requireNotNull(m.closeFailure)
                assertEquals(1, calls)
                assertTrue(m.answerClose(first))
                assertEquals(PdfModel.Close.Failed, m.saveForClose())
                val second = requireNotNull(m.closeFailure)
                assertFalse(m.answerClose(first))
                assertTrue(m.closeFailure === second)
                assertEquals(PdfModel.Close.Failed, m.saveForClose())
                assertEquals(2, calls)
                assertTrue(m.answerClose(second))
                m.notice = "Signed"
                assertEquals(PdfModel.Close.Saved, m.saveForClose())
                assertEquals(PdfModel.Close.Saved, m.saveForClose())
                assertEquals(3, calls)
                m.close()
            }
            real.runTransfers(30_000u, null)
            assertTrue(webSide(s, FORM).contains("\"name\":[\"Ada\"]"))
        }
    }

    @Test
    fun annotateFillSaveAndSign() = runBlocking {
        StandIn().use { s ->
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            core.refreshFolder("/Documents")
            val entry = core.fileEntry(FORM)!!
            var sent = 0
            val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
            val m = onMain { PdfModel(core, entry, tmp.newFolder("cache"), { sent++ }, scope).also { it.open() } }
            until { onMain { m.phase } == PdfModel.Phase.Ready }
            assertEquals(2, onMain { m.sizes.size })
            assertEquals(listOf("Harbour", "Tides", "Charts"), onMain { m.outline.map { it.title } })
            assertEquals(listOf("name", "agree", "size", "colour"), onMain { m.fieldOrder.map { it.name } })
            assertTrue(onMain { m.mayEdit })

            // Annotate: the shown copy changes, the history grows.
            val v0 = onMain { m.version }
            onMain { m.ink(0, listOf(listOf(PdfPoint(80.0, 80.0), PdfPoint(160.0, 90.0)))) }
            until { onMain { m.version } > v0 && onMain { m.canUndo } }
            onMain { m.shape(1, PdfShape.Oval(PdfRect(80.0, 600.0, 200.0, 680.0))) }
            onMain { m.textBox(0, PdfRect(300.0, 120.0, 480.0, 144.0), "Low tide") }
            onMain { m.erase(1, PdfPoint(140.0, 640.0)) }
            onMain { m.undo() }
            withContext(Dispatchers.Main) { m.settle() }
            until { onMain { m.canRedo } }
            onMain { m.redo() }
            // A field, found by its place on the page, filled.
            val name = onMain { m.fieldOrder[0] }
            val w = name.widgets[0]
            assertEquals(0, onMain { m.fieldAt(w.page.toInt(), PdfPoint((w.rect.x0 + w.rect.x1) / 2, (w.rect.y0 + w.rect.y1) / 2)) })
            onMain { m.fill("name", PdfFieldInput.Text("Ada")) }
            onMain { m.fill("agree", PdfFieldInput.Check(true)) }
            onMain { m.fill("size", PdfFieldInput.Radio("large")) }
            onMain { m.fill("colour", PdfFieldInput.Choice(listOf("Blue"))) }
            withContext(Dispatchers.Main) { m.settle() }
            assertEquals(listOf("Blue"), onMain { m.fields.first { it.name == "colour" }.value })

            // Saved and sent: the web reads the same comments and values.
            val upload = withContext(Dispatchers.Main) { m.save() }
            assertNotNull(upload)
            assertEquals(1, sent)
            core.runTransfers(30_000u, listOf(upload!!))
            val web = webSide(s, FORM)
            assertTrue(web, web.contains("\"kind\":\"Ink\"") && web.contains("\"kind\":\"FreeText\""))
            assertFalse("the erased oval stays erased", web.contains("\"kind\":\"Circle\""))
            assertTrue(web, web.contains("\"name\":[\"Ada\"]"))
            assertTrue(web, web.contains("\"size\":[\"large\"]"))
            assertTrue(web, web.contains("\"colour\":[\"Blue\"]"))
            assertFalse(onMain { m.canUndo })

            // Sign with a drawn signature saved on Hearth.
            val id = core.addSignature(SignatureRole.SIGNATURE, SignatureSource.DRAWN, DOT)
            val level = withContext(Dispatchers.Main) { m.sign(SignPlace(0u, 72.0, 650.0, 170.0, 56.0, null), id, SignWith.HEARTH, nameDate = false) }
            assertEquals("B-B", level)
            assertTrue(webSide(s, FORM).contains("\"markId\":$id"))
            // "Show name and date" off reaches Hearth.
            assertTrue(webSide(s, FORM).contains("\"hideDetails\":true"))
            until { onMain { m.phase } == PdfModel.Phase.Ready }
            onMain { m.close() }
        }
    }

    @Test
    fun lockedFormSignedInItsField() = runBlocking {
        StandIn().use { s ->
            val core = testCore(s.origin, tmp.root)
            core.signIn("demo", "demo")
            core.refreshFolder("/Documents")
            val entry = core.fileEntry(LOCKED)!!
            val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
            val m = onMain { PdfModel(core, entry, tmp.newFolder("cache"), {}, scope).also { it.open() } }
            until { onMain { m.phase } == PdfModel.Phase.Ready }
            assertTrue(onMain { m.mayEdit })

            val field = m.firstSignatureField()!!
            assertEquals("signature", field.name)
            val near = PdfPoint(field.rect.x1 + 10, (field.rect.y0 + field.rect.y1) / 2)
            assertEquals("signature", m.signatureField(0, near)?.name)
            assertEquals(null, m.signatureField(0, PdfPoint(300.0, 100.0)))
            assertEquals(null, m.signRefusal(true, SignWith.PICTURE))
            assertEquals("This form only allows signing in its signature boxes", m.signRefusal(false, SignWith.PICTURE))
            assertNotNull(m.signRefusal(true, SignWith.HEARTH))

            val id = core.addSignature(SignatureRole.SIGNATURE, SignatureSource.DRAWN, DOT)
            val r = field.rect
            val place = SignPlace(0u, r.x0, r.y0, r.x1 - r.x0, r.y1 - r.y0, null)
            // Drawn on the page: refused up front, nothing is sent.
            assertEquals(null, withContext(Dispatchers.Main) { m.sign(place, id, SignWith.PICTURE) })
            assertEquals("This form only allows signing in its signature boxes", onMain { m.notice })
            assertFalse(webSide(s, LOCKED).contains("\"markId\""))
            onMain { m.notice = null }

            // Sign directly from a text field without tapping Done.
            onMain {
                m.goToField(0)
                m.editFieldText("Ada!")
                m.editFieldText("Ada")
            }
            // Going to the background queued this save. Nothing has sent
            // it yet, so Sign must still wait for it.
            assertNotNull(withContext(Dispatchers.Main) { m.save() })
            assertFalse(webSide(s, LOCKED).contains("\"name\":[\"Ada\"]"))
            val before = onMain { m.version }
            val level = withContext(Dispatchers.Main) { m.sign(place.copy(field = field.name), id, SignWith.PICTURE) }
            assertEquals(onMain { m.notice }, "picture", level)
            val web = webSide(s, LOCKED)
            assertTrue(web, web.contains("\"name\":[\"Ada\"]"))
            assertTrue(web, web.contains("\"field\":\"signature\""))
            assertTrue(web, web.contains("\"markId\":$id"))
            onMain {
                assertEquals(PdfModel.Phase.Ready, m.phase)
                assertTrue(m.version > before)
                assertEquals(Tool.Read, m.tool)
                assertEquals(null, m.field)
                assertEquals("Ada", m.fieldOrder.first().value.first())
                m.close()
            }
        }
    }

    companion object {
        const val FORM = "/Documents/Harbour form.pdf"
        const val LOCKED = "/Documents/Locked form.pdf"

        /** A 1 x 1 PNG. */
        val DOT = byteArrayOf(
            0x89.toByte(), 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0,
            0, 0, 0x1f, 0x15, 0xc4.toByte(), 0x89.toByte(), 0, 0, 0, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c.toByte(), 0x63, 0x60, 0, 0, 0, 2, 0, 1,
            0xe5.toByte(), 0x27, 0xde.toByte(), 0xfc.toByte(), 0, 0, 0, 0, 0x49, 0x45, 0x4e, 0x44, 0xae.toByte(), 0x42, 0x60, 0x82.toByte(),
        )
    }
}
