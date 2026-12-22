package com.danvics.hearth.notes

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.webkit.MimeTypeMap
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.content.IntentCompat
import androidx.lifecycle.lifecycleScope
import com.danvics.hearth.R
import com.danvics.hearth.app.HearthApplication
import com.danvics.hearth.app.MainActivity
import com.danvics.hearth.app.words
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.files.FilesModel
import com.danvics.hearth.files.FolderPicker
import com.danvics.hearth.files.OfficeDocs
import com.danvics.hearth.share.ShareDestination
import com.danvics.hearth.share.ShareTarget
import com.danvics.hearth.share.SharedKind
import com.danvics.hearth.shortcuts.AppShortcuts
import com.danvics.hearth.transfers.Uploads
import com.danvics.hearth.ui.HearthTheme
import java.time.Instant
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import com.danvics.hearth.shared.R as SharedR

/**
 * Hearth in Android's share sheet, with one choice at the top (Maintainer,
 * 2026-12-10): Files, where shared photos and files are uploaded into a
 * folder picked (the one used last is offered, else My files), or Note,
 * Quick capture's sheet, where words, links and pictures become a page in
 * Quick Notes. A share of photos or files starts on Files, words and
 * links on Note. Files' Save copies each stream into the core's staging
 * folder under its own name while the sheet shows that it works (the
 * sender's grant ends with this activity), queues them as new files (a
 * name the folder has becomes "Name (2).ext", never a conflict) and
 * WorkManager sends them under the transfers' notification; "Uploading"
 * is said as the sheet closes. One office document shared alone is
 * opened instead (Open: brought into the folder and opened in Office,
 * what MainActivity's own share target did; one Hearth in the share
 * sheet, not two). Note's Save files the page and says "Added to Quick
 * Notes". A failure is said, the sheet left open. Signed out, Hearth
 * opens to sign in.
 */
class CaptureActivity : ComponentActivity() {
    /** Files' Save at work (the streams being copied, a document brought). */
    private var busy by mutableStateOf(false)

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        val services = (application as HearthApplication).current()
        if (services == null || !services.signedIn()) {
            startActivity(Intent(this, MainActivity::class.java))
            finish()
            return
        }
        val core = services.hearth
        val shared = Shared.read(this, intent)
        setContent {
            HearthTheme(primary = core.account()?.primary.orEmpty()) {
                var destination by remember { mutableStateOf(ShareTarget.destination(shared.streams.size)) }
                val choice: @Composable () -> Unit = { DestinationChoice(destination) { destination = it } }
                when (destination) {
                    ShareDestination.FILES ->
                        FilesShareSheet(core, shared, choice, busy, onSave = { dir -> saveFiles(core, shared, dir) }, onDismiss = { finish() })
                    ShareDestination.NOTE -> {
                        var draft by remember { mutableStateOf<CaptureDraft?>(null) }
                        LaunchedEffect(Unit) { draft = Shared.draft(this@CaptureActivity, shared) }
                        draft?.let { d ->
                            CaptureSheet(d, voice = false, onSave = { saveNote(core, it) }, onDismiss = { finish() }, title = choice)
                        }
                    }
                }
            }
        }
    }

    /** The streams copied and queued into [dir] while this activity
     *  holds the sender's grant, then "Uploading" and back; one office
     *  document brought into [dir] and opened in Office. A failure is
     *  said and the sheet stays. */
    private fun saveFiles(core: HearthInterface, shared: Shared.Items, dir: String) {
        val app = applicationContext
        busy = true
        lifecycleScope.launch {
            try {
                if (shared.office) {
                    val s = shared.streams.single()
                    val made = OfficeDocs.bring(this@CaptureActivity, core, s.uri, s.name, dir)
                    startActivity(AppShortcuts.openFile(app, made.path).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                } else {
                    withContext(Dispatchers.IO) {
                        // Cancel while a file is still being read (slow, from
                        // the network): it is not uploaded after all.
                        Uploads.queueShared(app, core, shared.streams.map { it.uri }, dir, shared.streams.map { it.name }) { isActive }
                    }
                    Toast.makeText(app, R.string.uploading, Toast.LENGTH_SHORT).show()
                }
                ShareFolder.remember(app, dir)
                finish()
            } catch (e: CoreException) {
                busy = false
                Toast.makeText(app, e.words(), Toast.LENGTH_LONG).show()
            } catch (e: java.io.IOException) {
                busy = false
                Toast.makeText(app, e.message ?: app.getString(R.string.failed), Toast.LENGTH_LONG).show()
            }
        }
    }

    /** Files the capture on the process's own scope (the sheet and this
     *  activity close at once), says so, and goes back. */
    private fun saveNote(core: HearthInterface, draft: CaptureDraft) {
        val app = applicationContext
        background.launch {
            try {
                Captures.save(core, draft)
                say(app, app.getString(R.string.added_to_quick_notes), Toast.LENGTH_SHORT)
            } catch (e: CoreException) {
                say(app, e.words(), Toast.LENGTH_LONG)
            }
        }
        finish()
    }

    private fun CoroutineScope.say(context: Context, text: String, length: Int) {
        launch(Dispatchers.Main) { Toast.makeText(context, text, length).show() }
    }

    private companion object {
        /** Saves from the share sheet outlive the activity. */
        val background = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    }
}

/** Files or Note. */
@Composable
private fun DestinationChoice(selected: ShareDestination, onSelect: (ShareDestination) -> Unit) {
    SingleChoiceSegmentedButtonRow(Modifier.testTag("share-choice")) {
        ShareDestination.entries.forEachIndexed { i, d ->
            SegmentedButton(
                selected = d == selected,
                onClick = { onSelect(d) },
                shape = SegmentedButtonDefaults.itemShape(i, ShareDestination.entries.size),
                modifier = Modifier.testTag("share-choice-${d.name.lowercase()}"),
            ) { Text(stringResource(if (d == ShareDestination.FILES) R.string.files else R.string.note)) }
        }
    }
}

/** Files: the folder (Change picks another), the items with the names
 *  they keep; Save. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun FilesShareSheet(
    core: HearthInterface,
    shared: Shared.Items,
    choice: @Composable () -> Unit,
    busy: Boolean,
    onSave: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    val context = LocalContext.current
    var folder by remember { mutableStateOf(ShareFolder.last(context)) }
    var picking by remember { mutableStateOf(false) }
    val names = remember(shared) { ShareTarget.distinct(shared.streams.map { it.name }) }
    if (picking) {
        FolderPicker(
            core, R.string.folder, R.string.choose, null,
            onPick = { folder = it; picking = false }, onDismiss = { picking = false }, start = folder, itsOwnFolder = true,
        )
    }
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = sheet, containerColor = MaterialTheme.colorScheme.surfaceContainer) {
        Column(Modifier.navigationBarsPadding().imePadding().testTag("share-files")) {
            Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                TextButton(onClick = onDismiss, modifier = Modifier.testTag("share-cancel")) { Text(stringResource(SharedR.string.cancel)) }
                Row(Modifier.weight(1f), horizontalArrangement = Arrangement.Center) { choice() }
                if (busy) {
                    CircularProgressIndicator(Modifier.padding(horizontal = 16.dp).size(24.dp).testTag("share-busy"), strokeWidth = 2.dp)
                } else {
                    TextButton(onClick = { onSave(folder) }, enabled = shared.streams.isNotEmpty(), modifier = Modifier.testTag("share-save")) {
                        // An office document alone opens in Office.
                        Text(stringResource(if (shared.office) R.string.open else R.string.save))
                    }
                }
            }
            Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Icon(painterResource(R.drawable.ic_folder), null)
                Text(
                    if (folder == FilesModel.ROOT) stringResource(R.string.my_files) else folder.trim('/').replace("/", " › "),
                    style = MaterialTheme.typography.bodyLarge,
                    modifier = Modifier.weight(1f).padding(start = 12.dp).testTag("share-folder"),
                )
                TextButton(onClick = { picking = true }, modifier = Modifier.testTag("share-folder-change")) {
                    Text(stringResource(R.string.change))
                }
            }
            HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
            LazyColumn(Modifier.fillMaxWidth().padding(vertical = 8.dp)) {
                items(shared.streams.size) { i ->
                    val s = shared.streams[i]
                    Row(
                        Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 8.dp).testTag("share-item"),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        val icon = when (s.kind) {
                            SharedKind.PICTURE -> R.drawable.ic_file_image
                            SharedKind.MOVIE -> R.drawable.ic_file_video
                            SharedKind.FILE -> R.drawable.ic_file
                        }
                        Icon(painterResource(icon), null, Modifier.size(24.dp))
                        Spacer(Modifier.width(12.dp))
                        Text(names[i], style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
                    }
                }
            }
        }
    }
}

/** The folder the last share went to (SharedPreferences "share"), else
 *  My files. */
internal object ShareFolder {
    private const val PREFS = "share"
    private const val LAST_FOLDER = "last-folder"

    fun last(context: Context): String =
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(LAST_FOLDER, null) ?: FilesModel.ROOT

    fun remember(context: Context, folder: String) {
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putString(LAST_FOLDER, folder).apply()
    }
}

/** What a share intent carries. */
internal object Shared {
    /** A shared stream, its name (its own, else one made of its kind and
     *  the time), kind and type. */
    data class Stream(val uri: Uri, val name: String, val kind: SharedKind, val mime: String?)

    /** The words (subject and text), the links among them, the streams. */
    data class Items(val text: List<String>, val links: List<String>, val streams: List<Stream>) {
        /** One office document alone: Files opens it in Office. */
        val office: Boolean get() = streams.size == 1 && OfficeDocs.accepts(streams[0].name, streams[0].mime)
    }

    /** The intent's words and streams; nothing is copied yet. */
    fun read(context: Context, intent: Intent): Items {
        val words = listOfNotNull(
            intent.getStringExtra(Intent.EXTRA_SUBJECT),
            intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString(),
        ).map { it.trim() }.filter { it.isNotEmpty() }.distinct()
        val (links, text) = words.partition(::isAddress)
        val now = Instant.now()
        val types = MimeTypeMap.getSingleton()
        val streams = streams(intent).map { uri ->
            val mime = runCatching { context.contentResolver.getType(uri) }.getOrNull()
                ?: types.getMimeTypeFromExtension(MimeTypeMap.getFileExtensionFromUrl(uri.toString()).lowercase())
            val kind = ShareTarget.kind(mime)
            val own = runCatching { Uploads.nameOf(context, uri) }.getOrNull()?.takeIf { it.isNotBlank() && it != "file" }
            Stream(uri, own ?: ShareTarget.dated(kind, mime?.let(types::getExtensionFromMimeType), now), kind, mime)
        }
        return Items(text, links, streams)
    }

    /** Note's draft: the words, the links, and every picture (copied
     *  into the capture's folder: the sender's grant ends with this
     *  activity). */
    suspend fun draft(context: Context, items: Items): CaptureDraft {
        val pictures = items.streams.filter { it.kind == SharedKind.PICTURE }.mapNotNull { Captures.keep(context, it.uri) }
        return CaptureDraft(text = items.text.joinToString("\n"), links = items.links, pictures = pictures)
    }

    /** Whether [s] is a web address alone (the core takes such a line as
     *  a link too; here it shows as one in the sheet). */
    fun isAddress(s: String): Boolean =
        (s.startsWith("https://") || s.startsWith("http://")) && s.none(Char::isWhitespace)

    /** The streams an ACTION_SEND or ACTION_SEND_MULTIPLE carries. */
    private fun streams(i: Intent): List<Uri> = when (i.action) {
        Intent.ACTION_SEND -> listOfNotNull(IntentCompat.getParcelableExtra(i, Intent.EXTRA_STREAM, Uri::class.java))
        Intent.ACTION_SEND_MULTIPLE -> IntentCompat.getParcelableArrayListExtra(i, Intent.EXTRA_STREAM, Uri::class.java).orEmpty()
        else -> emptyList()
    }
}
