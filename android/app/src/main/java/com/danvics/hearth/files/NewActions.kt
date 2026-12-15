package com.danvics.hearth.files

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.core.content.FileProvider
import com.danvics.hearth.R
import com.danvics.hearth.platform.rememberCameraShot
import com.danvics.hearth.ui.NavRow
import java.io.File
import java.time.LocalDateTime
import java.time.format.DateTimeFormatter

/**
 * What can be made or added, wherever it is offered (Home's round
 * actions, the New button's sheet, Files' New button on tablets): a note
 * and a Quick capture (in Notes, when the account has it: [note] and
 * [capture] are null otherwise), a text file (opened in the text
 * editor), a scan, a photo taken now, photos and videos, files, a
 * folder. Each file adds to the folder [into] answers when it is
 * started.
 */
class NewActions internal constructor(
    val note: (() -> Unit)?,
    val text: () -> Unit,
    val scan: () -> Unit,
    val photo: () -> Unit,
    val media: () -> Unit,
    val files: () -> Unit,
    val folder: () -> Unit,
    val capture: (() -> Unit)? = null,
    /** A new document, spreadsheet or presentation (in Office, when the
     *  account has it: null otherwise). */
    val office: ((com.danvics.hearth.core.OfficeKind) -> Unit)? = null,
    /** A new Typst document (null: not offered here). */
    val typst: (() -> Unit)? = null,
)

/**
 * [NewActions] for [model]: the document scanner, the system's own
 * pickers and camera, their results uploaded into [into]'s answer at the
 * time each was started. [onFolder] asks for the new folder's name and
 * [onScan] for a scan's name and place (their dialogs belong to the
 * screen), each with the folder it goes into. [onNote] shows Notes with a
 * new page and [onCapture] Quick capture's sheet (null: the account has
 * no Notes). [onOffice] asks for a new document's name with the folder it
 * goes into (null: no Office).
 */
@Composable
fun rememberNewActions(
    model: FilesModel,
    into: () -> String,
    onFolder: (String) -> Unit,
    onScan: (Scan, String) -> Unit,
    onScanFailed: (String) -> Unit,
    onNote: (() -> Unit)? = null,
    onCapture: (() -> Unit)? = null,
    onOffice: ((com.danvics.hearth.core.OfficeKind, String) -> Unit)? = null,
    onTypst: ((String) -> Unit)? = null,
): NewActions {
    val context = LocalContext.current
    // Where the picker's or camera's result goes: fixed when it was started.
    // Both are kept through the activity being recreated behind the
    // camera or picker, since the result is delivered after it.
    var target by rememberSaveable { mutableStateOf(FilesModel.ROOT) }
    var shot by rememberCameraShot()
    val camera = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture()) { ok ->
        val f = shot ?: return@rememberLauncherForActivityResult
        shot = null
        if (ok && f.length() > 0) {
            val name = "IMG_" + LocalDateTime.now().format(DateTimeFormatter.ofPattern("yyyyMMdd_HHmmss")) + ".jpg"
            val staged = com.danvics.hearth.transfers.Uploads.stage(model.core, name)
            if (f.renameTo(staged)) model.uploadStaged(staged, name, target)
        } else {
            f.delete()
        }
    }
    // Photos and videos through the system's documents picker (its Images
    // and Videos), not the photo picker: the photo picker names every item
    // by its media number (1000000123.mp4) and has no way to the file's own
    // name; the documents picker hands the original under its name.
    val photos = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { model.upload(it, target) }
    val files = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { model.upload(it, target) }
    val scanner = rememberScanner(onScanned = { onScan(it, target) }, onFailed = onScanFailed)
    return remember(model, onNote != null, onCapture != null, onOffice != null, onTypst != null) {
        NewActions(
            note = onNote,
            text = { model.newTextFile(into()) },
            scan = {
                target = into()
                scanner()
            },
            photo = {
                target = into()
                val dir = File(context.cacheDir, "camera").apply { mkdirs() }
                val f = File(dir, "${System.nanoTime()}.jpg").also { shot = it }
                camera.launch(FileProvider.getUriForFile(context, context.packageName + ".camera", f))
            },
            media = {
                target = into()
                photos.launch(arrayOf("image/*", "video/*"))
            },
            files = {
                target = into()
                val seam = TestSeams.pickFiles
                if (seam != null) model.upload(seam(), target) else files.launch(arrayOf("*/*"))
            },
            folder = { onFolder(into()) },
            capture = onCapture,
            office = onOffice?.let { o -> { kind -> o(kind, into()) } },
            typst = onTypst?.let { t -> { t(into()) } },
        )
    }
}

/** The New button's sheet: the [actions] as rows, New note and Quick
 *  capture first, New text file, then Office's documents. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun NewSheet(actions: NewActions, onDismiss: () -> Unit) {
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = sheet, containerColor = MaterialTheme.colorScheme.surfaceContainer) {
        Column(Modifier.navigationBarsPadding().padding(bottom = 8.dp).testTag("new-sheet")) {
            actions.note?.let { note ->
                NavRow(R.drawable.ic_app_notes, stringResource(R.string.new_note), "new-note") { onDismiss(); note() }
            }
            actions.capture?.let { capture ->
                NavRow(R.drawable.ic_note_quick, stringResource(R.string.quick_capture), "new-capture") { onDismiss(); capture() }
            }
            NavRow(R.drawable.ic_file_document, stringResource(R.string.new_text_file), "new-text") { onDismiss(); actions.text() }
            actions.office?.let { office ->
                for (c in OfficeChoice.ALL) {
                    NavRow(c.icon, stringResource(c.title), c.tag) { onDismiss(); office(c.kind) }
                }
            }
            actions.typst?.let { typst ->
                NavRow(R.drawable.ic_code, stringResource(R.string.new_typst), "new-typst") { onDismiss(); typst() }
            }
            NavRow(R.drawable.ic_scan, stringResource(R.string.scan), "new-scan") { onDismiss(); actions.scan() }
            NavRow(R.drawable.ic_image_add, stringResource(R.string.upload_photos), "new-media") { onDismiss(); actions.media() }
            NavRow(R.drawable.ic_upload, stringResource(R.string.upload_files), "new-files") { onDismiss(); actions.files() }
            NavRow(R.drawable.ic_camera, stringResource(R.string.take_photo), "new-photo") { onDismiss(); actions.photo() }
            NavRow(R.drawable.ic_folder_plus, stringResource(R.string.new_folder), "new-folder") { onDismiss(); actions.folder() }
        }
    }
}
