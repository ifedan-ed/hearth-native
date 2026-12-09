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
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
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
 * A text or Markdown file opened from Files, shown in the app: Markdown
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
fun TextViewer(opened: Opening.Text, onShare: () -> Unit, onDownload: () -> Unit, onLink: (String) -> Unit, onClose: () -> Unit) {
    val page by produceState<TextPage?>(null, opened.local) {
        value = withContext(Dispatchers.IO) {
            val text = runCatching { readText(File(opened.local)) }.getOrDefault("")
            if (Opening.isMarkdown(opened.entry)) TextPage.Markdown(copilotMarkdown(text)) else TextPage.Plain(text.lines())
        }
    }
    Dialog(onDismissRequest = onClose, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        BackHandler(onBack = onClose)
        Surface(Modifier.fillMaxSize().testTag("text-viewer"), color = MaterialTheme.colorScheme.background) {
            Column(Modifier.statusBarsPadding().navigationBarsPadding()) {
                HearthTopBar(opened.entry.name, onBack = onClose, backTag = "text-viewer-close") {
                    IconButton(onClick = onShare, modifier = Modifier.testTag("text-viewer-share")) {
                        Icon(painterResource(R.drawable.ic_share), stringResource(R.string.share))
                    }
                    IconButton(onClick = onDownload, modifier = Modifier.testTag("text-viewer-download")) {
                        Icon(painterResource(R.drawable.ic_download), stringResource(R.string.download))
                    }
                }
                val padding = PaddingValues(horizontal = 16.dp, vertical = 12.dp)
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
