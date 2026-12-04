package com.danvics.hearth.files

import com.danvics.hearth.shared.R as SharedR
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import androidx.core.content.IntentCompat
import com.danvics.hearth.R
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.FileEntry
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.OfficeKind
import com.danvics.hearth.core.OfficeTemplate
import com.danvics.hearth.core.TypstTemplate
import com.danvics.hearth.core.officeExtension
import com.danvics.hearth.app.words
import com.danvics.hearth.transfers.Uploads
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/*
 * Office around its editor: New's document, spreadsheet and presentation
 * (Hearth makes the file in the folder, blank in the admins' format or
 * from a shared template, as the web's New does), and an office document
 * another app opens or shares with Hearth, brought into a folder of
 * Hearth's. Either way the file then opens in Office's editor (its
 * /office/<id> page, FilesModel.openFile), which saves to that file.
 *
 * Where a handed-over document goes (Maintainer, 2026-12-04): the person picks
 * the folder; the one offered is the folder the last document went to,
 * else My files. Never over a file already there: a taken name becomes
 * "Name (2).docx", as Hearth names new documents (the core's
 * office_import).
 */

/** New's choice for [kind]: its label, the name a new one starts with
 *  (the web's), and its icon. */
data class OfficeChoice(val kind: OfficeKind, val title: Int, val startName: Int, val icon: Int, val tag: String) {
    companion object {
        /** New's three, in the web's order. */
        val ALL = listOf(
            OfficeChoice(OfficeKind.DOCUMENT, R.string.new_document, R.string.document_name, R.drawable.ic_file_document, "new-document"),
            OfficeChoice(OfficeKind.SPREADSHEET, R.string.new_spreadsheet, R.string.spreadsheet_name, R.drawable.ic_file_sheet, "new-spreadsheet"),
            OfficeChoice(OfficeKind.PRESENTATION, R.string.new_presentation, R.string.presentation_name, R.drawable.ic_file_slides, "new-presentation"),
        )

        fun of(kind: OfficeKind): OfficeChoice = ALL.first { it.kind == kind }
    }
}

/** New Typst document's choices: where it starts, its label and the
 *  name it starts with (the web's NewTypst). */
data class TypstChoice(val template: TypstTemplate, val label: Int, val startName: String) {
    companion object {
        val ALL = listOf(
            TypstChoice(TypstTemplate.BLANK, R.string.blank, "Document"),
            TypstChoice(TypstTemplate.LETTER, R.string.typst_letter, "Letter"),
            TypstChoice(TypstTemplate.REPORT, R.string.typst_report, "Report"),
            TypstChoice(TypstTemplate.CV, R.string.typst_cv, "CV"),
        )

        /** The name after picking [next]: an untouched name follows the
         *  choice, one the person typed stays. */
        fun nameAfter(name: String, next: TypstChoice): String = if (ALL.any { it.startName == name }) next.startName else name

        /** The file's name as it will be made: ".typ" once. */
        fun fileName(name: String, choice: TypstChoice): String {
            val base = name.trim().ifEmpty { choice.startName }
            return (if (base.endsWith(".typ", true)) base.dropLast(4) else base) + ".typ"
        }
    }
}

/** The rules of New's documents and handed-over ones, apart from the
 *  screens (tested on the JVM against the stand-in). */
object OfficeDocs {
    /** The file's name as New will make it: [name] (or [start] when
     *  blank) with the template's extension or [format]'s. */
    fun fileName(kind: OfficeKind, format: String, name: String, start: String, template: OfficeTemplate?): String {
        val ext = template?.ext ?: officeExtension(kind, format).orEmpty()
        val base = name.trim().ifEmpty { start }
        return if (ext.isEmpty()) base else "$base.$ext"
    }

    /** A folder as the person reads it: every folder from My files
     *  down ("/Documents/Projects" reads "Documents › Projects"). */
    fun where(folder: String): String = folder.trim('/').split('/').joinToString(" › ")

    /** Whether a file named [name] or of [mime] is one Hearth takes from
     *  other apps: a kind Office edits (the manifest's filter). */
    fun accepts(name: String?, mime: String?): Boolean =
        // MIME types compared in lower case, as Android keeps them (MIMES
        // and the manifest's filter are written so).
        name?.substringAfterLast('.', "")?.lowercase() in WebKind.OFFICE || mime?.lowercase() in MIMES

    /** The document another app opened (VIEW) or shared (SEND) with
     *  Hearth, or null for any other intent. */
    fun handedOver(context: Context, intent: Intent): Uri? {
        val uri = when (intent.action) {
            Intent.ACTION_VIEW -> intent.data?.takeIf { it.scheme == "content" || it.scheme == "file" }
            Intent.ACTION_SEND -> IntentCompat.getParcelableExtra(intent, Intent.EXTRA_STREAM, Uri::class.java)
            else -> null
        } ?: return null
        val name = runCatching { Uploads.nameOf(context, uri) }.getOrNull()
        val mime = intent.type ?: runCatching { context.contentResolver.getType(uri) }.getOrNull()
        return uri.takeIf { accepts(name, mime) }
    }

    /** The folder the last handed-over document went to (SharedPreferences
     *  "office"), else My files. */
    fun lastFolder(context: Context): String =
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(LAST_FOLDER, null) ?: FilesModel.ROOT

    private fun rememberFolder(context: Context, folder: String) {
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putString(LAST_FOLDER, folder).apply()
    }

    /**
     * Copies [uri] into the core's staging folder and brings it into
     * [folder] as [name] (sent now: the core's office_import); answers
     * the file in Hearth. The folder is remembered for the next one only
     * when it worked.
     */
    suspend fun bring(context: Context, core: HearthInterface, uri: Uri, name: String, folder: String): FileEntry {
        val staged = withContext(Dispatchers.IO) {
            Uploads.stage(core, name).also { out ->
                val input = context.contentResolver.openInputStream(uri) ?: throw java.io.IOException(name)
                input.use { i -> out.outputStream().use { i.copyTo(it) } }
            }
        }
        val entry = withContext(Dispatchers.Default) { core.officeImport(staged.path, folder, name) }
        rememberFolder(context, folder)
        return entry
    }

    /** The MIME types the manifest names for Open in Hearth. */
    val MIMES = setOf(
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "application/vnd.ms-word.document.macroenabled.12",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.template",
        "application/msword",
        "application/vnd.oasis.opendocument.text",
        "application/vnd.oasis.opendocument.text-template",
        "application/rtf", "text/rtf",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "application/vnd.ms-excel.sheet.macroenabled.12",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.template",
        "application/vnd.ms-excel",
        "application/vnd.oasis.opendocument.spreadsheet",
        "application/vnd.oasis.opendocument.spreadsheet-template",
        "text/csv", "text/comma-separated-values",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "application/vnd.ms-powerpoint.presentation.macroenabled.12",
        "application/vnd.openxmlformats-officedocument.presentationml.template",
        "application/vnd.openxmlformats-officedocument.presentationml.slideshow",
        "application/vnd.ms-powerpoint",
        "application/vnd.oasis.opendocument.presentation",
        "application/vnd.oasis.opendocument.presentation-template",
    )

    private const val PREFS = "office"
    private const val LAST_FOLDER = "last-folder"
}

/** Hearth's words for a refusal, or the exception's own. */
private fun Throwable.said(): String = (this as? CoreException)?.words() ?: message.orEmpty()

/**
 * New document, spreadsheet or presentation in [dir]: the name (selected
 * for typing over), Blank or a shared template of the kind, Create. The
 * made file goes to [onMade] (which opens it in Office).
 */
@Composable
fun NewDocumentDialog(core: HearthInterface, kind: OfficeKind, dir: String, format: String, onMade: (FileEntry) -> Unit, onDismiss: () -> Unit) {
    val choice = OfficeChoice.of(kind)
    val start = stringResource(choice.startName)
    var name by remember { mutableStateOf(TextFieldValue(start, TextRange(0, start.length))) }
    var templates by remember { mutableStateOf(emptyList<OfficeTemplate>()) }
    var template by remember { mutableStateOf<OfficeTemplate?>(null) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) {
        focus.requestFocus()
        // Offline: no templates, Blank stays.
        templates = runCatching { withContext(Dispatchers.Default) { core.officeTemplates() } }.getOrDefault(emptyList()).filter { it.kind == kind }
    }
    val create = {
        busy = true
        error = null
        scope.launch {
            try {
                onMade(withContext(Dispatchers.Default) { core.officeNew(dir, kind, name.text.trim(), template?.id) })
            } catch (e: CoreException) {
                error = e.said()
            } finally {
                busy = false
            }
        }
        Unit
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        icon = { Icon(painterResource(choice.icon), null) },
        title = { Text(stringResource(choice.title)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                OutlinedTextField(
                    name, { name = it }, singleLine = true, label = { Text(stringResource(R.string.name)) },
                    supportingText = { Text(OfficeDocs.fileName(kind, format, name.text, start, template), modifier = Modifier.testTag("office-file-name")) },
                    isError = error != null,
                    shape = MaterialTheme.shapes.medium,
                    modifier = Modifier.fillMaxWidth().focusRequester(focus).testTag("office-name"),
                )
                if (templates.isNotEmpty()) {
                    Text(stringResource(R.string.template), style = MaterialTheme.typography.labelLarge)
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        FilterChip(selected = template == null, onClick = { template = null }, label = { Text(stringResource(R.string.blank)) },
                            modifier = Modifier.testTag("office-template:blank"))
                        for (t in templates) {
                            FilterChip(selected = template == t, onClick = { template = t }, label = { Text(t.name) },
                                modifier = Modifier.testTag("office-template:${t.name}"))
                        }
                    }
                }
                error?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.testTag("office-error")) }
            }
        },
        confirmButton = {
            if (busy) {
                CircularProgressIndicator(Modifier.testTag("office-busy"))
            } else {
                TextButton(onClick = create, enabled = name.text.isNotBlank(), modifier = Modifier.testTag("office-create")) {
                    Text(stringResource(R.string.create))
                }
            }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(SharedR.string.cancel)) } },
    )
}

/**
 * A document another app handed over ([uri]): its name, the folder it
 * goes into (the last one used, else My files; Change picks another),
 * Open. The file in Hearth goes to [onMade] (which opens it in Office).
 */
@Composable
fun OfficeImportDialog(core: HearthInterface, uri: Uri, onMade: (FileEntry) -> Unit, onDismiss: () -> Unit) {
    val context = LocalContext.current
    val name = remember(uri) { runCatching { Uploads.nameOf(context, uri) }.getOrDefault("Document") }
    var folder by remember { mutableStateOf(OfficeDocs.lastFolder(context)) }
    var picking by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val failed = stringResource(R.string.failed)
    val scope = rememberCoroutineScope()
    if (picking) {
        FolderPicker(core, R.string.folder, R.string.open, null, onPick = { folder = it; picking = false }, onDismiss = { picking = false })
        return
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.open_in_hearth)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(name, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.testTag("office-import-name"))
                // The whole destination, every folder on the way, wrapped
                // onto as many lines as it needs in the room left beside
                // Change (never cut short: it is what the person checks
                // before Open). A FlowRow cut it short on tablets.
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Icon(painterResource(R.drawable.ic_folder), null)
                    Text(
                        if (folder == FilesModel.ROOT) stringResource(R.string.my_files) else OfficeDocs.where(folder),
                        style = MaterialTheme.typography.bodyLarge,
                        modifier = Modifier.weight(1f).padding(start = 12.dp).testTag("office-import-folder"),
                    )
                    TextButton(onClick = { picking = true }, enabled = !busy, modifier = Modifier.testTag("office-import-change")) {
                        Text(stringResource(R.string.change))
                    }
                }
                error?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.testTag("office-error")) }
            }
        },
        confirmButton = {
            if (busy) {
                CircularProgressIndicator(Modifier.testTag("office-busy"))
            } else {
                TextButton(onClick = create, enabled = name.text.isNotBlank(), modifier = Modifier.testTag("office-create")) {
                    Text(stringResource(R.string.create))
                }
            }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(SharedR.string.cancel)) } },
    )
}

/**
 * A document another app handed over ([uri]): its name, the folder it
 * goes into (the last one used, else My files; Change picks another),
 * Open. The file in Hearth goes to [onMade] (which opens it in Office).
 */
@Composable
fun OfficeImportDialog(core: HearthInterface, uri: Uri, onMade: (FileEntry) -> Unit, onDismiss: () -> Unit) {
    val context = LocalContext.current
    val name = remember(uri) { runCatching { Uploads.nameOf(context, uri) }.getOrDefault("Document") }
    var folder by remember { mutableStateOf(OfficeDocs.lastFolder(context)) }
    var picking by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val failed = stringResource(R.string.failed)
    val scope = rememberCoroutineScope()
    if (picking) {
        FolderPicker(core, R.string.folder, R.string.open, null, onPick = { folder = it; picking = false }, onDismiss = { picking = false })
        return
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.open_in_hearth)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(name, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.testTag("office-import-name"))
                // The whole destination, every folder on the way, wrapped
                // onto as many lines as it needs (never cut short: it is
                // what the person checks before Open); Change beside it,
                // or on the line below when it does not fit.
                androidx.compose.foundation.layout.FlowRow(
                    Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Row(Modifier.align(Alignment.CenterVertically), verticalAlignment = Alignment.CenterVertically) {
                        Icon(painterResource(R.drawable.ic_folder), null)
                        Text(
                            if (folder == FilesModel.ROOT) stringResource(R.string.my_files) else OfficeDocs.where(folder),
                            style = MaterialTheme.typography.bodyLarge,
                            modifier = Modifier.padding(start = 12.dp).testTag("office-import-folder"),
                        )
                    }
                    TextButton(
                        onClick = { picking = true }, enabled = !busy,
                        modifier = Modifier.align(Alignment.CenterVertically).testTag("office-import-change"),
                    ) {
                        Text(stringResource(R.string.change))
                    }
                }
                error?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.testTag("office-error")) }
            }
        },
        confirmButton = {
            if (busy) {
                CircularProgressIndicator(Modifier.testTag("office-busy"))
            } else {
                TextButton(onClick = {
                    busy = true
                    error = null
                    scope.launch {
                        // Any failure is said in the dialog: a hand-over never
                        // ends quietly with no file.
                        try {
                            onMade(OfficeDocs.bring(context, core, uri, name, folder))
                        } catch (e: kotlinx.coroutines.CancellationException) {
                            throw e
                        } catch (e: Exception) {
                            error = e.said().ifEmpty { failed }
                        } finally {
                            busy = false
                        }
                    }
                }, modifier = Modifier.testTag("office-import-open")) { Text(stringResource(R.string.open)) }
            }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(SharedR.string.cancel)) } },
    )
}

/**
 * New Typst document in [dir]: where it starts (Blank, a letter, a report,
 * a CV), its name (following the choice until the person types their
 * own), Create. The made file goes to [onMade] (which opens it in the
 * Typst editor).
 */
@Composable
fun NewTypstDialog(core: HearthInterface, dir: String, onMade: (FileEntry) -> Unit, onDismiss: () -> Unit) {
    var choice by remember { mutableStateOf(TypstChoice.ALL.first()) }
    var name by remember { mutableStateOf(TextFieldValue(choice.startName, TextRange(0, choice.startName.length))) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    AlertDialog(
        onDismissRequest = onDismiss,
        icon = { Icon(painterResource(R.drawable.ic_code), null) },
        title = { Text(stringResource(R.string.new_typst)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                androidx.compose.foundation.layout.FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    for (c in TypstChoice.ALL) {
                        FilterChip(selected = c == choice, onClick = {
                            val next = TypstChoice.nameAfter(name.text, c)
                            if (next != name.text) name = TextFieldValue(next, TextRange(0, next.length))
                            choice = c
                        }, label = { Text(stringResource(c.label)) }, modifier = Modifier.testTag("typst-template:${c.template.name}"))
                    }
                }
                OutlinedTextField(
                    name, { name = it }, singleLine = true, label = { Text(stringResource(R.string.name)) },
                    supportingText = { Text(TypstChoice.fileName(name.text, choice), modifier = Modifier.testTag("typst-file-name")) },
                    isError = error != null,
                    shape = MaterialTheme.shapes.medium,
                    modifier = Modifier.fillMaxWidth().testTag("typst-name"),
                )
                error?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.testTag("office-error")) }
            }
        },
        confirmButton = {
            if (busy) {
                CircularProgressIndicator(Modifier.testTag("office-busy"))
            } else {
                TextButton(onClick = {
                    busy = true
                    error = null
                    scope.launch {
                        try {
                            onMade(withContext(Dispatchers.Default) { core.typstNew(dir, name.text.trim(), choice.template) })
                        } catch (e: CoreException) {
                            error = e.said()
                        } finally {
                            busy = false
                        }
                    }
                }, enabled = name.text.isNotBlank(), modifier = Modifier.testTag("typst-create")) { Text(stringResource(R.string.create)) }
            }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(SharedR.string.cancel)) } },
    )
}
