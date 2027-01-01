package com.danvics.hearth

import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.Point
import android.graphics.pdf.PdfRenderer
import android.graphics.pdf.models.selection.SelectionBoundary
import android.os.Build
import android.os.ParcelFileDescriptor
import android.os.ext.SdkExtensions
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.danvics.hearth.core.PdfDocument
import com.danvics.hearth.core.PdfColor
import com.danvics.hearth.core.PdfCommentStyle
import com.danvics.hearth.core.PdfFormMark
import com.danvics.hearth.core.PdfGlyph
import com.danvics.hearth.core.PdfPoint
import com.danvics.hearth.core.PdfRect
import com.danvics.hearth.pdf.PageBitmaps
import com.danvics.hearth.pdf.annotatedPageDescriptor
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import kotlin.math.abs

/**
 * PdfRenderer and the core's engine agree on a small corpus (a form with
 * an outline, a long text, a turned page): the same page sizes, and the
 * text the engine places where PdfRenderer draws it. Each line's box from
 * the engine is checked against the ink PdfRenderer puts down around it
 * (the ink's middle within [TOLERANCE] points of the box's), and where the
 * device has PdfRenderer's own text (Android 15's extension 13) its line
 * boxes against the engine's too. The screens draw with PdfRenderer and
 * place every press, highlight and comment with the engine: if the two
 * disagreed, a stroke would land beside the finger.
 */
@RunWith(AndroidJUnit4::class)
class PdfAgreementTest {
    @Before fun clean() = Device.resetStandin()

    /** The screen's renderer must actually draw the three marks, not
     *  just save them. The top margin of the test PDF is empty. */
    @Test
    fun printedBoxMarksAppearOnThePage() = runBlocking {
        val core = Device.signedInDemo()
        core.refreshFolder("/Documents")
        val local = core.openFile(CORPUS.first()).local
        val shown = File.createTempFile("pdf-marks-", ".pdf", File(local).parentFile)
        val doc = PdfDocument.open(local, null)
        try {
            val marks = listOf(PdfFormMark.TICK, PdfFormMark.CROSS, PdfFormMark.DOT)
            for ((i, mark) in marks.withIndex()) doc.markBox(0u, PdfPoint(120.0 + 30 * i, 20.0), mark, "demo")
            val style = PdfCommentStyle(color = PdfColor(0u, 0u, 0u), opacity = null, width = 2.0)
            doc.addInk(0u, listOf(listOf(PdfPoint(200.0, 15.0), PdfPoint(220.0, 25.0))), style, "", "demo")
            doc.addTextBox(0u, PdfRect(230.0, 10.0, 325.0, 32.0), "Ada", null, style, "demo")
            doc.writeShown(shown.path)
            val folder = requireNotNull(shown.parentFile)
            PageBitmaps { doc.annotatedPageDescriptor(it, folder) }.use { pictures ->
                val width = (doc.pageSizes()[0].width * SCALE).toInt()
                val bitmap = requireNotNull(pictures.page(shown, 1, 0, width))
                for ((i, mark) in marks.withIndex()) {
                    val x = 120.0 + 30 * i
                    val ink = inkMiddle(bitmap, x - 6, 14.0, x + 6, 26.0)
                    assertNotNull("$mark is missing", ink)
                    assertEquals("$mark x", x, ink!![0], TOLERANCE)
                    assertEquals("$mark y", 20.0, ink[1], TOLERANCE)
                }
                assertNotNull("missing pen stroke", inkMiddle(bitmap, 199.0, 14.0, 221.0, 26.0))
                assertNotNull("missing text", inkMiddle(bitmap, 233.0, 13.0, 322.0, 29.0))
                val dot = requireNotNull(doc.commentAt(0u, PdfPoint(180.0, 20.0), 0.0))
                doc.deleteComment(0u, dot.index)
                doc.writeShown(shown.path)
                val erased = requireNotNull(pictures.page(shown, 2, 0, width))
                assertTrue("dot was not removed", inkMiddle(erased, 174.0, 14.0, 186.0, 26.0) == null)
                assertTrue(doc.undo())
                doc.writeShown(shown.path)
                val restored = requireNotNull(pictures.page(shown, 3, 0, width))
                assertNotNull("undo did not restore the dot", inkMiddle(restored, 174.0, 14.0, 186.0, 26.0))
            }
        } finally {
            doc.close()
            shown.delete()
        }
    }

    @Test
    fun sizesAndTextPlacesAgree() = runBlocking {
        val core = Device.signedInDemo()
        core.refreshFolder("/Documents")
        for (path in CORPUS) {
            val local = core.openFile(path).local
            val doc = PdfDocument.open(local, null)
            ParcelFileDescriptor.open(File(local), ParcelFileDescriptor.MODE_READ_ONLY).use { fd ->
                PdfRenderer(fd).use { renderer ->
                    val sizes = doc.pageSizes()
                    assertEquals(path, sizes.size, renderer.pageCount)
                    for (i in 0 until minOf(sizes.size, PAGES_CHECKED)) {
                        renderer.openPage(i).use { page ->
                            assertEquals("$path p${i + 1} width", sizes[i].width, page.width.toDouble(), 1.0)
                            assertEquals("$path p${i + 1} height", sizes[i].height, page.height.toDouble(), 1.0)
                            val grouped = doc.pageText(i.toUInt()).glyphs.filter { it.text.isNotBlank() }.groupBy { it.line }.values
                            val lines = grouped.map(::box)
                            assertTrue("$path p${i + 1}: no text", lines.isNotEmpty())
                            inkAgrees(path, i, page, lines)
                            if (hasRendererText()) rendererTextAgrees(path, i, page, grouped.toList())
                        }
                    }
                }
            }
            doc.close()
        }
    }

    /** A line's box (x0, y0, x1, y1) in points, from its glyphs. */
    private fun box(glyphs: List<PdfGlyph>) = doubleArrayOf(
        glyphs.minOf { it.rect.x0 }, glyphs.minOf { it.rect.y0 }, glyphs.maxOf { it.rect.x1 }, glyphs.maxOf { it.rect.y1 },
    )

    /** The page drawn at [SCALE] pixels a point; each of the first lines'
     *  ink (the dark pixels in its box, a little widened) centred on the
     *  engine's box: closely across the line, loosely along it (glyph
     *  boxes hold their advance, ink only the strokes). */
    private fun inkAgrees(path: String, i: Int, page: PdfRenderer.Page, lines: List<DoubleArray>) {
        val w = (page.width * SCALE).toInt()
        val h = (page.height * SCALE).toInt()
        val bitmap = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        bitmap.eraseColor(Color.WHITE)
        page.render(bitmap, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
        for (b in lines.take(LINES_CHECKED)) {
            val across = b[2] - b[0] > b[3] - b[1] // a turned page's line runs down
            // Widened a little across the line, so ink a little off still counts.
            val pad = if (across) doubleArrayOf(0.0, 2.0) else doubleArrayOf(2.0, 0.0)
            val ink = inkMiddle(bitmap, b[0] - pad[0], b[1] - pad[1], b[2] + pad[0], b[3] + pad[1])
            val mid = doubleArrayOf((b[0] + b[2]) / 2, (b[1] + b[3]) / 2)
            assertTrue("$path p${i + 1}: no ink in ${b.toList()}", ink != null)
            assertEquals("$path p${i + 1} ink x of ${b.toList()}", mid[0], ink!![0], TOLERANCE * if (across) 4 else 1)
            assertEquals("$path p${i + 1} ink y of ${b.toList()}", mid[1], ink[1], TOLERANCE * if (across) 1 else 4)
        }
        bitmap.recycle()
    }

    /** The middle (points) of the dark pixels in a box, or none. */
    private fun inkMiddle(bitmap: Bitmap, x0: Double, y0: Double, x1: Double, y1: Double): DoubleArray? {
        var n = 0L
        var sx = 0.0
        var sy = 0.0
        val px0 = (x0 * SCALE).toInt().coerceIn(0, bitmap.width - 1)
        val px1 = (x1 * SCALE).toInt().coerceIn(0, bitmap.width - 1)
        val py0 = (y0 * SCALE).toInt().coerceIn(0, bitmap.height - 1)
        val py1 = (y1 * SCALE).toInt().coerceIn(0, bitmap.height - 1)
        for (y in py0..py1) for (x in px0..px1) {
            if (Color.red(bitmap.getPixel(x, y)) < DARK) {
                n++
                sx += x
                sy += y
            }
        }
        return if (n == 0L) null else doubleArrayOf((sx / n + 0.5) / SCALE, (sy / n + 0.5) / SCALE)
    }

    /** Android 15's own text, where there. Its page text
     *  (getTextContents) comes without places by design ("unbounded"
     *  text: PdfPageTextContent made from the raw text has no bounds), so
     *  it is checked for the words; the places come from a selection
     *  along each of the first engine lines (selectContent, from its first
     *  glyph's middle to its last one's: along the text's own direction,
     *  which on a turned page runs up or down the page as shown), whose
     *  text must be that line's and whose boxes must hold the line's
     *  middle. A selection with no boxes fails, saying what came back. */
    @android.annotation.SuppressLint("NewApi")
    private fun rendererTextAgrees(path: String, i: Int, page: PdfRenderer.Page, lines: List<List<PdfGlyph>>) {
        val contents = page.textContents
        val words = contents.joinToString("") { it.text }.filterNot(Char::isWhitespace)
        assertTrue("$path p${i + 1}: PdfRenderer found no text (${contents.size} parts)", words.isNotEmpty())
        for (glyphs in lines.take(LINES_CHECKED)) {
            val t = glyphs.joinToString("") { it.text }
            val want = t.filterNot(Char::isWhitespace)
            assertTrue("$path p${i + 1}: \"$t\" not in PdfRenderer's text", words.contains(want))
            fun middle(g: PdfGlyph) = Point(((g.rect.x0 + g.rect.x1) / 2).toInt(), ((g.rect.y0 + g.rect.y1) / 2).toInt())
            val selection = page.selectContent(SelectionBoundary(middle(glyphs.first())), SelectionBoundary(middle(glyphs.last())))
            assertNotNull("$path p${i + 1}: no selection along \"$t\"", selection)
            val parts = selection!!.selectedTextContents
            val got = parts.joinToString("") { it.text }.filterNot(Char::isWhitespace)
            val boxes = parts.flatMap { it.bounds }
            assertTrue("$path p${i + 1}: selection along \"$t\" has no boxes (${parts.size} parts, text \"$got\")", boxes.isNotEmpty())
            // Each end may lose half a glyph to the boundary at its middle.
            assertTrue("$path p${i + 1}: selection \"$got\", engine \"$t\"", want.contains(got) && got.length >= want.length - 2)
            val b = box(glyphs)
            val mx = (b[0] + b[2]) / 2
            val my = (b[1] + b[3]) / 2
            assertTrue(
                "$path p${i + 1}: line ${b.toList()} outside PdfRenderer's boxes $boxes",
                boxes.any { r -> mx >= r.left - TOLERANCE && mx <= r.right + TOLERANCE && my >= r.top - TOLERANCE && my <= r.bottom + TOLERANCE },
            )
        }
    }

    private fun hasRendererText() =
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.VANILLA_ICE_CREAM && SdkExtensions.getExtensionVersion(Build.VERSION_CODES.S) >= 13

    companion object {
        /** The stand-in's PDFs: a form with an outline, 60 pages of text,
         *  pages turned by 90 degrees. */
        val CORPUS = listOf("/Documents/Harbour form.pdf", "/Documents/Long read.pdf", "/Documents/Turned.pdf")
        const val PAGES_CHECKED = 3
        const val LINES_CHECKED = 6
        const val SCALE = 2.0
        /** How far apart (points) the two may place a line. */
        const val TOLERANCE = 2.0
        /** A pixel darker than this (red, 0..255) is ink. */
        const val DARK = 128
    }
}
