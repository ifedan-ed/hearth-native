package com.danvics.hearth.notes

import com.danvics.hearth.shared.R as SharedR
import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import com.danvics.hearth.R
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.NoteCaptureInput
import com.danvics.hearth.ui.Pictures
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * What Quick capture holds before it is saved: words (a line that is
 * only an address is a link), shared links, pictures and a recording
 * with its transcription. The files are the app's until saved, then the
 * core's. Serializable: the sheet keeps it while the phone is turned.
 */
data class CaptureDraft(
    val text: String = "",
    val links: List<String> = emptyList(),
    val pictures: List<File> = emptyList(),
    val voice: File? = null,
    val transcript: String = "",
) : java.io.Serializable {
    /** Nothing to save. */
    val empty: Boolean get() = text.isBlank() && links.isEmpty() && pictures.isEmpty() && voice == null
}

/** Quick capture's saving, shared by the app and the share sheet's
 *  capture. */
object Captures {
    /** Where the app keeps a capture's files until it is saved. */
    fun dir(context: Context): File = File(context.cacheDir, "capture").apply { mkdirs() }

    /**
     * [draft] as a page in the inbox (Quick Notes), on the device at once
     * and offline too; then what waits for Hearth is sent (the pictures,
     * the recording, links' titles and pictures), or later when Hearth
     * cannot be reached now. Answers the page's id.
     */
    suspend fun save(core: HearthInterface, draft: CaptureDraft): String = withContext(Dispatchers.IO) {
        val now = System.currentTimeMillis()
        val id = core.notesCapture(
            NoteCaptureInput(
                text = draft.text,
                links = draft.links,
                pictures = draft.pictures.map { it.path },
                voice = draft.voice?.path.orEmpty(),
                transcript = draft.transcript,
                nowMs = now,
                utcOffsetMin = java.util.TimeZone.getDefault().getOffset(now) / 60_000,
            ),
        )
        try {
            core.notesSendPending()
        } catch (e: CoreException.Offline) {
            // Kept: the next refresh sends it.
        }
        id
    }

    /** A picked picture copied into a folder of its own in the
     *  capture's (the picker's grant ends with the sheet), under its own
     *  name: the note's attachment is called that. Null when it cannot
     *  be read. */
    private suspend fun keep(context: Context, uri: Uri): File? = withContext(Dispatchers.IO) {
        val name = com.danvics.hearth.transfers.Uploads.nameOf(context, uri)
        val out = File(File(dir(context), System.nanoTime().toString()).apply { mkdirs() }, name.replace('/', '_'))
        try {
            context.contentResolver.openInputStream(uri)?.use { input -> out.outputStream().use { input.copyTo(it) } }?.let { out }
        } catch (e: java.io.IOException) {
            null
        } catch (e: SecurityException) {
            null
        }
    }

    /** The pictures of [uris] kept; that some could not be read is said. */
    suspend fun keepAll(context: Context, uris: List<Uri>): List<File> {
        val kept = uris.mapNotNull { keep(context, it) }
        if (kept.size < uris.size) android.widget.Toast.makeText(context, R.string.pictures_not_read, android.widget.Toast.LENGTH_LONG).show()
        return kept
    }
}

/**
 * Quick capture's sheet: the words first (the keyboard up at once), the
 * pictures added, a recording; Photos, Camera and Record in its bar (no
 * Record in the share sheet's capture: [voice] false); Save files the
 * capture into Quick Notes and closes at once ([onSave]); closed without
 * saving, its pictures and recording are thrown away. [title]: what the
 * head shows in place of "Quick capture" (the share sheet's choice of
 * Files or Note).
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun CaptureSheet(
    initial: CaptureDraft,
    voice: Boolean,
    onSave: (CaptureDraft) -> Unit,
    onDismiss: () -> Unit,
    title: (@Composable () -> Unit)? = null,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var draft by rememberSaveable { mutableStateOf(initial) }
    val recorder = remember { VoiceRecorder(Captures.dir(context)) }
    var recording by remember { mutableStateOf(false) }
    var transcribing by remember { mutableStateOf(false) }
    var shot by rememberSaveable { mutableStateOf<File?>(null) }
    val focus = remember { FocusRequester() }
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true)

    fun addPictures(uris: List<Uri>) {
        scope.launch {
            val kept = Captures.keepAll(context, uris)
            draft = draft.copy(pictures = draft.pictures + kept)
        }
    }
    val photos = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia()) { addPictures(it) }
    val camera = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture()) { ok ->
        val f = shot ?: return@rememberLauncherForActivityResult
        shot = null
        if (ok && f.length() > 0) draft = draft.copy(pictures = draft.pictures + f) else f.delete()
    }
    fun record() {
        recorder.start()
        recording = true
    }
    val mic = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted -> if (granted) record() }
    fun stop() {
        recording = false
        val wav = recorder.stop() ?: return
        draft = draft.copy(voice = wav, transcript = "")
        transcribing = true
        scope.launch {
            val words = com.danvics.hearth.platform.OnDeviceSpeech.words(context, wav)
            if (draft.voice == wav) draft = draft.copy(transcript = words)
            transcribing = false
        }
    }
    // Closed without saving: the capture's files go.
    fun cancel() {
        draft.pictures.forEach(File::delete)
        draft.voice?.delete()
        onDismiss()
    }
    // A sheet closed while recording keeps nothing of it.
    DisposableEffect(Unit) { onDispose { if (recorder.startedAt != 0L) recorder.discard() } }

    ModalBottomSheet(onDismissRequest = ::cancel, sheetState = sheet, containerColor = MaterialTheme.colorScheme.surfaceContainer) {
        Column(Modifier.navigationBarsPadding().imePadding().testTag("capture-sheet")) {
            Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                TextButton(onClick = ::cancel, modifier = Modifier.testTag("capture-cancel")) { Text(stringResource(SharedR.string.cancel)) }
                Box(Modifier.weight(1f)) {
                    if (title != null) title() else Text(stringResource(R.string.quick_capture), style = MaterialTheme.typography.titleMedium, maxLines = 1)
                }
                TextButton(
                    onClick = { onSave(draft) },
                    enabled = !draft.empty && !recording,
                    modifier = Modifier.testTag("capture-save"),
                ) { Text(stringResource(R.string.save)) }
            }
            val ink = MaterialTheme.colorScheme.onSurface
            Box(Modifier.fillMaxWidth().heightIn(min = 120.dp).padding(horizontal = 20.dp, vertical = 8.dp)) {
                if (draft.text.isEmpty()) {
                    Text(stringResource(R.string.capture_hint), style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
                BasicTextField(
                    draft.text, { draft = draft.copy(text = it) },
                    textStyle = MaterialTheme.typography.bodyLarge.copy(color = ink),
                    cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                    modifier = Modifier.fillMaxWidth().focusRequester(focus).testTag("capture-text"),
                )
                // The sheet has its own composition. Request focus once the field is attached.
                LaunchedEffect(focus) { focus.requestFocus() }
            }
            if (draft.links.isNotEmpty()) {
                for (l in draft.links) {
                    Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                        Icon(painterResource(R.drawable.ic_link), null, Modifier.size(20.dp), tint = MaterialTheme.colorScheme.primary)
                        Spacer(Modifier.width(8.dp))
                        Text(l, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.primary, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
            if (draft.pictures.isNotEmpty()) {
                LazyRow(Modifier.fillMaxWidth().padding(vertical = 8.dp).testTag("capture-pictures"), horizontalArrangement = Arrangement.spacedBy(8.dp), contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 20.dp)) {
                    items(draft.pictures, key = { it.path }) { f ->
                        Thumb(f) { draft = draft.copy(pictures = draft.pictures - f); f.delete() }
                    }
                }
            }
            if (recording || draft.voice != null) {
                VoiceRow(recording, recorder.startedAt, draft.transcript, transcribing, onStop = ::stop, onRemove = {
                    draft.voice?.delete()
                    draft = draft.copy(voice = null, transcript = "")
                })
            }
            HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
            Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                IconButton(onClick = {
                    val seam = com.danvics.hearth.files.TestSeams.pickPictures
                    if (seam != null) addPictures(seam()) else photos.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
                }, modifier = Modifier.testTag("capture-photos")) {
                    Icon(painterResource(R.drawable.ic_image_add), stringResource(R.string.photos))
                }
                IconButton(onClick = {
                    val dir = File(context.cacheDir, "camera").apply { mkdirs() }
                    val f = File(dir, "Photo-${System.nanoTime()}.jpg").also { shot = it }
                    camera.launch(FileProvider.getUriForFile(context, context.packageName + ".camera", f))
                }, modifier = Modifier.testTag("capture-camera")) {
                    Icon(painterResource(R.drawable.ic_camera), stringResource(R.string.take_photo))
                }
                if (voice && !recording && draft.voice == null) {
                    IconButton(onClick = {
                        if (ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) record()
                        else mic.launch(Manifest.permission.RECORD_AUDIO)
                    }, modifier = Modifier.testTag("capture-record")) {
                        Icon(painterResource(R.drawable.ic_mic), stringResource(R.string.record))
                    }
                }
            }
        }
    }
}

/** A picture added: small, its corners rounded, a cross that takes it
 *  out. */
@Composable
private fun Thumb(file: File, onRemove: () -> Unit) {
    val picture by produceState<ImageBitmap?>(null, file) {
        value = withContext(Dispatchers.IO) { Pictures.decode(file.path, 192)?.asImageBitmap() }
    }
    Box(Modifier.size(72.dp).clip(RoundedCornerShape(10.dp)).background(MaterialTheme.colorScheme.surfaceVariant).testTag("capture-picture")) {
        picture?.let { Image(it, null, Modifier.size(72.dp), contentScale = ContentScale.Crop) }
        Box(
            Modifier.align(Alignment.TopEnd).padding(4.dp).size(22.dp).background(Color.Black.copy(alpha = 0.55f), CircleShape),
            contentAlignment = Alignment.Center,
        ) {
            IconButton(onClick = onRemove, modifier = Modifier.size(22.dp)) {
                Icon(painterResource(R.drawable.ic_close), stringResource(R.string.remove), Modifier.size(14.dp), tint = Color.White)
            }
        }
    }
}

/** The recording: while it records, a red dot, the time and Stop; after,
 *  "Voice note" with its transcription (when the phone made one) and a
 *  cross that takes it out. */
@Composable
private fun VoiceRow(recording: Boolean, startedAt: Long, transcript: String, transcribing: Boolean, onStop: () -> Unit, onRemove: () -> Unit) {
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(recording) {
        while (recording) {
            now = System.currentTimeMillis()
            delay(250)
        }
    }
    Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 8.dp).testTag("capture-voice"), verticalAlignment = Alignment.CenterVertically) {
        if (recording) {
            Box(Modifier.size(10.dp).background(MaterialTheme.colorScheme.error, CircleShape))
            Spacer(Modifier.width(12.dp))
            val s = ((now - startedAt).coerceAtLeast(0) / 1000).toInt()
            Text("%d:%02d".format(s / 60, s % 60), style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f).testTag("capture-timer"))
            TextButton(onClick = onStop, modifier = Modifier.testTag("capture-stop")) {
                Icon(painterResource(R.drawable.ic_stop), null, Modifier.size(18.dp))
                Spacer(Modifier.width(6.dp))
                Text(stringResource(R.string.stop))
            }
        } else {
            Icon(painterResource(R.drawable.ic_mic), null, Modifier.size(20.dp), tint = MaterialTheme.colorScheme.primary)
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f)) {
                Text(stringResource(R.string.voice_note), style = MaterialTheme.typography.bodyLarge)
                if (transcript.isNotEmpty() || transcribing) {
                    Text(
                        if (transcribing) "…" else transcript, style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 2, overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            IconButton(onClick = onRemove, modifier = Modifier.testTag("capture-voice-remove")) {
                Icon(painterResource(R.drawable.ic_close), stringResource(R.string.remove), Modifier.size(18.dp))
            }
        }
    }
}
