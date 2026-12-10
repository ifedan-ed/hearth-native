package com.danvics.hearth.files

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.danvics.hearth.R
import com.danvics.hearth.copilot.MdActions
import com.danvics.hearth.copilot.MdBlocks
import com.danvics.hearth.core.MdBlock
import com.danvics.hearth.core.copilotMarkdown
import com.danvics.hearth.ui.HearthTopBar
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File

/** What the viewer shows of a text file: Markdown as the core reads it,
 *  or its lines as they are. */
private sealed interface TextPage {
    class Markdown(val blocks: List<MdBlock>) : TextPage
    class Plain(val lines: List<String>) : TextPage
}

/**
 * A text or Markdown file opened from Files, shown in the app (a .txt
 * file edited too: Edit, then Done, as the web's text editor; New text
 * file opens its file straight in the editor): Markdown
 * drawn as the Copilot's answers are (headings, lists, code, tables,
 * links that open), anything else as its lines in a fixed-width face;
 * the text can be selected and copied. Share sends the file through the
 * share sheet and Download saves it to the device's Downloads, as Files'
 * own actions do. Before this a text file went to whatever app the phone
 * had for it: a chooser between a browser and an HTML viewer for .txt,
 * and nothing at all for .md.
 *
 * A file is read up to [TEXT_LIMIT] bytes (a log of hundreds of megabytes
 * is not for a phone's memory); the lines are drawn as they come into
 * view.
 */
@Composable
fun TextViewer(
    opened: Opening.Text,
    onShare: () -> Unit,
    onDownload: () -> Unit,
    onLink: (String) -> Unit,
    onSave: (String) -> Unit,
    onClose: () -> Unit,
) {
    val editable = Opening.isEditableText(opened.entry)
    // The file's words as read, then as last saved.
    var saved by remember(opened.local) { mutableStateOf<String?>(null) }
    var editing by remember(opened.local) { mutableStateOf(editable && opened.editing) }
    var draft by remember(opened.local) { mutableStateOf("") }
    LaunchedEffect(opened.local) {
        val text = withContext(Dispatchers.IO) { runCatching { readText(File(opened.local)) }.getOrDefault("") }
        saved = text
        draft = text
    }
    val page = remember(saved) {
        saved?.let { if (Opening.isMarkdown(opened.entry)) TextPage.Markdown(copilotMarkdown(it)) else TextPage.Plain(it.lines()) }
    }
    // Done: the words saved when they changed; the viewer again.
    fun done() {
        if (draft != saved) onSave(draft)
        saved = draft
        editing = false
    }
    // Leaving while editing keeps the words.
    fun close() {
        if (editing) done()
        onClose()
    }
    Dialog(onDismissRequest = ::close, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        BackHandler(onBack = ::close)
        Surface(Modifier.fillMaxSize().imePadding().testTag("text-viewer"), color = MaterialTheme.colorScheme.background) {
            Column(Modifier.statusBarsPadding().navigationBarsPadding()) {
                HearthTopBar(opened.entry.name, onBack = ::close, backTag = "text-viewer-close") {
                    if (editing) {
                        IconButton(onClick = ::done, modifier = Modifier.testTag("text-editor-done")) {
                            Icon(painterResource(R.drawable.ic_check), stringResource(R.string.done))
                        }
                    } else {
                        if (editable && saved != null) {
                            IconButton(onClick = { editing = true }, modifier = Modifier.testTag("text-viewer-edit")) {
                                Icon(painterResource(R.drawable.ic_edit), stringResource(R.string.edit))
                            }
                        }
                        IconButton(onClick = onShare, modifier = Modifier.testTag("text-viewer-share")) {
                            Icon(painterResource(R.drawable.ic_share), stringResource(R.string.share))
                        }
                        IconButton(onClick = onDownload, modifier = Modifier.testTag("text-viewer-download")) {
                            Icon(painterResource(R.drawable.ic_download), stringResource(R.string.download))
                        }
                    }
                }
                val padding = PaddingValues(horizontal = 16.dp, vertical = 12.dp)
                if (editing && saved != null) {
                    TextEditorField(draft, { draft = it }, Modifier.fillMaxSize().padding(padding))
                    return@Column
                }
                when (val p = page) {
                    null -> Unit
                    is TextPage.Markdown -> LazyColumn(Modifier.fillMaxSize().testTag("text-viewer-text"), contentPadding = padding) {
                        // One item: the Markdown is one selection, as an answer is.
                        item { MdBlocks(p.blocks, MdActions(onCite = {}, onLink = onLink)) }
                    }
                    is TextPage.Plain -> SelectionContainer {
                        LazyColumn(Modifier.fillMaxSize().testTag("text-viewer-text"), contentPadding = padding) {
                            items(p.lines) { line ->
                                Text(line, style = MaterialTheme.typography.bodyMedium.copy(fontFamily = FontFamily.Monospace))
                            }
                        }
                    }
                }
            }
        }
    }
}

/** The editor: the words in a fixed-width face, the keyboard up at once. */
@Composable
private fun TextEditorField(text: String, onChange: (String) -> Unit, modifier: Modifier) {
    val focus = remember { FocusRequester() }
    BasicTextField(
        text, onChange,
        textStyle = MaterialTheme.typography.bodyMedium.copy(fontFamily = FontFamily.Monospace, color = MaterialTheme.colorScheme.onSurface),
        cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
        modifier = modifier.focusRequester(focus).testTag("text-editor"),
    )
    LaunchedEffect(Unit) { focus.requestFocus() }
}

/** The most of a file the viewer reads. */
private const val TEXT_LIMIT = 2 * 1024 * 1024

/** The file's text, as UTF-8 (bytes that are none show as the
 *  replacement mark), its first [TEXT_LIMIT] bytes at most. */
private fun readText(file: File): String = file.inputStream().use { input ->
    val bytes = ByteArray(TEXT_LIMIT)
    var n = 0
    while (n < bytes.size) {
        val read = input.read(bytes, n, bytes.size - n)
        if (read < 0) break
        n += read
    }
    String(bytes, 0, n, Charsets.UTF_8)
}
