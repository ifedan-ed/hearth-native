package com.danvics.hearth.files

import android.app.Activity
import android.content.Context
import android.content.ContextWrapper
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.IntentSenderRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import com.danvics.hearth.core.pdfFromScan
import com.danvics.hearth.transfers.Uploads
import com.google.mlkit.vision.documentscanner.GmsDocumentScannerOptions
import com.google.mlkit.vision.documentscanner.GmsDocumentScanning
import com.google.mlkit.vision.documentscanner.GmsDocumentScanningResult
import java.io.File
import java.time.LocalDateTime
import java.time.format.DateTimeFormatter
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** A finished scan from the scanner: its pages' pictures (JPEG), in order. */
data class Scan(val pages: List<Uri>)

/** How a scan is saved. */
enum class ScanFormat { Pdf, Pictures }

/** The scan's naming, where it goes, its pages made and saved. */
object Scans {
    private val stamp = DateTimeFormatter.ofPattern("yyyy-MM-dd HH.mm")

    /** "Scan 2026-11-29 14.05" (the extension is added by the format). */
    fun defaultName(now: LocalDateTime = LocalDateTime.now()): String = "Scan " + now.format(stamp)

    /** [name] with the format's extension, once. */
    fun fileName(name: String, format: ScanFormat, page: Int? = null): String {
        val stem = name.trim().removeSuffix(".pdf").removeSuffix(".jpg").ifEmpty { defaultName() }
        return when (format) {
            ScanFormat.Pdf -> "$stem.pdf"
            ScanFormat.Pictures -> if (page == null) "$stem.jpg" else "$stem - $page.jpg"
        }
    }

    /** The folder scans went to last (SharedPreferences "scan"), else [fallback]. */
    fun lastFolder(context: Context, fallback: String): String =
        context.getSharedPreferences("scan", Context.MODE_PRIVATE).getString(LAST_FOLDER, null) ?: fallback

    fun rememberFolder(context: Context, folder: String) {
        context.getSharedPreferences("scan", Context.MODE_PRIVATE).edit().putString(LAST_FOLDER, folder).apply()
    }

    /**
     * The scanner's pages copied into a folder of the app's own (the
     * scanner's files are lent only for a while), in order.
     */
    suspend fun keep(context: Context, scan: Scan): List<File> = withContext(Dispatchers.IO) {
        val dir = File(context.cacheDir, "scan/${System.nanoTime()}").apply { mkdirs() }
        scan.pages.mapIndexed { i, uri ->
            File(dir, "page-${i + 1}.jpg").also { out ->
                context.contentResolver.openInputStream(uri)!!.use { input -> out.outputStream().use { input.copyTo(it) } }
            }
        }
    }

    /** [scan] as one PDF in the app's cache, named as scans are: a note's
     *  scan, put in as a file without the arrange screen. */
    suspend fun pdf(context: Context, scan: Scan): File = withContext(Dispatchers.IO) {
        val pages = keep(context, scan)
        val out = File(pages.first().parentFile, fileName(defaultName(), ScanFormat.Pdf))
        pdfFromScan(pages.map { it.path }, out.path)
        out
    }

    /** The pages kept for scans being arranged go (the arrange screen
     *  closed). */
    fun forget(context: Context) {
        File(context.cacheDir, "scan").deleteRecursively()
    }

    /**
     * Saves the arranged [pages] into [folder] as [format] named [name]:
     * each page's picture made again where it was turned or cropped, then
     * one PDF of them (the core's, the same file on every device) or the
     * pictures, staged in the core's folder and queued, so the upload goes
     * on in the background and waits for the network when there is none.
     * Hearth's text recognition makes the pages searchable once they
     * arrive.
     */
    suspend fun save(context: Context, model: FilesModel, pages: List<ScanPage>, name: String, format: ScanFormat, folder: String) {
        withContext(Dispatchers.IO) {
            val work = File(context.cacheDir, "scan-save/${System.nanoTime()}").apply { mkdirs() }
            try {
                val pictures = pages.mapIndexed { i, p -> if (p.changed) render(p, File(work, "page-${i + 1}.jpg")) else p.file }
                when (format) {
                    ScanFormat.Pdf -> {
                        val file = fileName(name, format)
                        val staged = Uploads.stage(model.core, file)
                        pdfFromScan(pictures.map { it.path }, staged.path)
                        model.uploadStaged(staged, file, folder)
                    }
                    ScanFormat.Pictures -> pictures.forEachIndexed { i, picture ->
                        val file = fileName(name, format, if (pictures.size > 1) i + 1 else null)
                        val staged = Uploads.stage(model.core, file)
                        picture.copyTo(staged, overwrite = true)
                        model.uploadStaged(staged, file, folder)
                    }
                }
            } finally {
                work.deleteRecursively()
                forget(context)
            }
        }
        rememberFolder(context, folder)
    }

    /** [page]'s picture turned and cropped as arranged, written to [out]
     *  as a JPEG. */
    private fun render(page: ScanPage, out: File): File {
        val full = BitmapFactory.decodeFile(page.file.path) ?: error("${page.file.name} is not a picture")
        val made = arranged(full, page)
        out.outputStream().use { made.compress(Bitmap.CompressFormat.JPEG, JPEG_QUALITY, it) }
        if (made !== full) made.recycle()
        full.recycle()
        return out
    }

    /** [picture] turned [ScanPage.turns] quarters clockwise and cropped
     *  to [ScanPage.crop]: the saved page and the grid's thumbnail alike. */
    fun arranged(picture: Bitmap, page: ScanPage): Bitmap {
        val turned = if (page.turns == 0) picture else Bitmap.createBitmap(
            picture, 0, 0, picture.width, picture.height, Matrix().apply { postRotate(90f * page.turns) }, true,
        )
        if (page.crop.whole) return turned
        val c = page.crop
        val x = (c.left * turned.width).toInt().coerceIn(0, turned.width - 1)
        val y = (c.top * turned.height).toInt().coerceIn(0, turned.height - 1)
        val w = ((c.right - c.left) * turned.width).toInt().coerceIn(1, turned.width - x)
        val h = ((c.bottom - c.top) * turned.height).toInt().coerceIn(1, turned.height - y)
        val cut = Bitmap.createBitmap(turned, x, y, w, h)
        if (turned !== picture && turned !== cut) turned.recycle()
        return cut
    }

    private const val LAST_FOLDER = "last-folder"

    /** The quality pages made again are written at (close to the
     *  scanner's own). */
    private const val JPEG_QUALITY = 90
}

/**
 * The scanner: Google's document scanner on the device (edges found,
 * cropped, straightened, filters, several pages, pictures from the
 * gallery too), its pages handed to [onScanned]. Test builds may stand
 * in a scan of their own (TestSeams.scan).
 */
@Composable
fun rememberScanner(onScanned: (Scan) -> Unit, onFailed: (String) -> Unit): () -> Unit {
    val context = LocalContext.current
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.StartIntentSenderForResult()) { r ->
        if (r.resultCode != Activity.RESULT_OK) return@rememberLauncherForActivityResult
        val result = GmsDocumentScanningResult.fromActivityResultIntent(r.data) ?: return@rememberLauncherForActivityResult
        val pages = result.pages.orEmpty().map { it.imageUri }
        if (pages.isNotEmpty()) onScanned(Scan(pages))
    }
    return remember(context) {
        {
            val seam = TestSeams.scan
            if (seam != null) {
                onScanned(seam())
            } else {
                // Pictures only: the PDF is made once the pages are
                // arranged (Scans.save).
                val options = GmsDocumentScannerOptions.Builder()
                    .setGalleryImportAllowed(true)
                    .setResultFormats(GmsDocumentScannerOptions.RESULT_FORMAT_JPEG)
                    .setScannerMode(GmsDocumentScannerOptions.SCANNER_MODE_FULL)
                    .build()
                // ML Kit starts here, at the first scan, not with the app
                // (its start-up provider is removed in the manifest).
                com.google.mlkit.common.sdkinternal.MlKitContext.initializeIfNeeded(context.applicationContext)
                GmsDocumentScanning.getClient(options).getStartScanIntent(context.activity())
                    .addOnSuccessListener { launcher.launch(IntentSenderRequest.Builder(it).build()) }
                    .addOnFailureListener { onFailed(it.message.orEmpty()) }
            }
        }
    }
}

/** The activity a composable's context wraps. */
private tailrec fun Context.activity(): Activity = when (this) {
    is Activity -> this
    is ContextWrapper -> baseContext.activity()
    else -> error("no activity")
}
