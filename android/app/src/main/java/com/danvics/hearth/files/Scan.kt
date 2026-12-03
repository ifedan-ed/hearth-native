package com.danvics.hearth.files

import com.danvics.hearth.shared.R as SharedR
import android.app.Activity
import android.content.Context
import android.content.ContextWrapper
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.IntentSenderRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.transfers.Uploads
import com.google.mlkit.vision.documentscanner.GmsDocumentScannerOptions
import com.google.mlkit.vision.documentscanner.GmsDocumentScanning
import com.google.mlkit.vision.documentscanner.GmsDocumentScanningResult
import java.io.File
import java.time.LocalDateTime
import java.time.format.DateTimeFormatter
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * A finished scan from the scanner: the pages as one PDF and as pictures
 * (JPEG), both on the device until saved.
 */
data class Scan(val pdf: Uri, val pages: List<Uri>)

/** How a scan is saved. */
enum class ScanFormat { Pdf, Pictures }

/** The scan's naming and where it goes. */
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
     * Stages and queues [scan] into [folder] as [format] named [name]: the
     * bytes are copied into the core's staging folder first and handed
     * over, so the upload goes on in the background and waits for the
     * network when there is none. Hearth's text recognition makes the
     * pages searchable once they arrive.
     */
    suspend fun save(context: Context, model: FilesModel, scan: Scan, name: String, format: ScanFormat, folder: String) {
        val parts = when (format) {
            ScanFormat.Pdf -> listOf(scan.pdf to fileName(name, format))
            ScanFormat.Pictures -> scan.pages.mapIndexed { i, uri ->
                uri to fileName(name, format, if (scan.pages.size > 1) i + 1 else null)
            }
        }
        for ((uri, file) in parts) {
            val staged = withContext(Dispatchers.IO) {
                Uploads.stage(model.core, file).also { out ->
                    context.contentResolver.openInputStream(uri)!!.use { input -> out.outputStream().use { input.copyTo(it) } }
                }
            }
            model.uploadStaged(staged, file, folder)
        }
        rememberFolder(context, folder)
    }

    private const val LAST_FOLDER = "last-folder"
}

/**
 * The scanner: Google's document scanner on the device (edges found,
 * cropped, straightened, filters, several pages, pictures from the
 * gallery too), its result handed to [onScanned]. Test builds may stand
 * in a scan of their own (TestSeams.scan).
 */
@Composable
fun rememberScanner(onScanned: (Scan) -> Unit, onFailed: (String) -> Unit): () -> Unit {
    val context = LocalContext.current
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.StartIntentSenderForResult()) { r ->
        if (r.resultCode != Activity.RESULT_OK) return@rememberLauncherForActivityResult
        val result = GmsDocumentScanningResult.fromActivityResultIntent(r.data) ?: return@rememberLauncherForActivityResult
        val pdf = result.pdf?.uri ?: return@rememberLauncherForActivityResult
        onScanned(Scan(pdf, result.pages.orEmpty().map { it.imageUri }))
    }
    return remember(context) {
        {
            val seam = TestSeams.scan
            if (seam != null) {
                onScanned(seam())
            } else {
                val options = GmsDocumentScannerOptions.Builder()
                    .setGalleryImportAllowed(true)
                    .setResultFormats(GmsDocumentScannerOptions.RESULT_FORMAT_PDF, GmsDocumentScannerOptions.RESULT_FORMAT_JPEG)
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

/**
 * Saving a scan: its name (selected for typing over), PDF or pictures,
 * and the folder (the last one scans went to, or [initialFolder]), which
 * Change picks from Hearth's folders.
 */
@Composable
fun ScanSaveDialog(model: FilesModel, scan: Scan, initialFolder: String, onDone: () -> Unit) {
    val context = LocalContext.current
    val first = remember { Scans.defaultName() }
    var name by remember { mutableStateOf(TextFieldValue(first, TextRange(0, first.length))) }
    var format by remember { mutableStateOf(ScanFormat.Pdf) }
    var folder by remember { mutableStateOf(Scans.lastFolder(context, initialFolder)) }
    var picking by remember { mutableStateOf(false) }
    if (picking) {
        FolderPicker(model.core, R.string.folder, R.string.save, null, onPick = { folder = it; picking = false }, onDismiss = { picking = false })
        return
    }
    AlertDialog(
        onDismissRequest = onDone,
        title = { Text(stringResource(R.string.save_scan)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                OutlinedTextField(
                    name, { name = it }, singleLine = true, label = { Text(stringResource(R.string.name)) },
                    shape = MaterialTheme.shapes.medium,
                    modifier = Modifier.fillMaxWidth().testTag("scan-name"),
                )
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    for (f in ScanFormat.entries) {
                        FilterChip(
                            selected = format == f, onClick = { format = f },
                            label = { Text(stringResource(if (f == ScanFormat.Pdf) R.string.as_pdf else R.string.as_pictures)) },
                            modifier = Modifier.testTag("scan-format:${f.name}"),
                        )
                    }
                }
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        if (folder == FilesModel.ROOT) stringResource(R.string.my_files) else folder.substringAfterLast('/'),
                        style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f).testTag("scan-folder"),
                    )
                    TextButton(onClick = { picking = true }, modifier = Modifier.testTag("scan-change-folder")) { Text(stringResource(R.string.change)) }
                }
            }
        },
        confirmButton = {
            TextButton(onClick = {
                val n = name.text
                val f = format
                val dir = folder
                val app = context.applicationContext
                model.background { Scans.save(app, model, scan, n, f, dir) }
                onDone()
            }, modifier = Modifier.testTag("scan-save")) { Text(stringResource(R.string.save)) }
        },
        dismissButton = { TextButton(onClick = onDone) { Text(stringResource(SharedR.string.cancel)) } },
    )
}
