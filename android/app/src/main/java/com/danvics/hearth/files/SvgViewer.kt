package com.danvics.hearth.files

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.produceState
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.danvics.hearth.R
import com.danvics.hearth.copilot.IsolatedPage
import com.danvics.hearth.copilot.svgZoomPage
import com.danvics.hearth.ui.HearthTopBar
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File

/**
 * An SVG drawing opened from Files (or a Copilot link to one), shown in
 * the app: the drawing as a picture in the isolated web view (an <img>,
 * so none of its scripts run and nothing loads), pinch and double tap to
 * zoom; Share sends the file through the share sheet and Download saves
 * it to the device's Downloads, as Files' own actions do. Android's photo
 * viewers cannot draw SVG (they showed a broken picture), so an SVG never
 * goes to them.
 */
@Composable
fun SvgViewer(opened: Opening.Svg, onShare: () -> Unit, onDownload: () -> Unit, onClose: () -> Unit) {
    val page by produceState<String?>(null, opened.local) {
        value = withContext(Dispatchers.IO) { runCatching { svgZoomPage(File(opened.local).readText()) }.getOrNull() }
    }
    Dialog(onDismissRequest = onClose, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        BackHandler(onBack = onClose)
        Surface(Modifier.fillMaxSize().testTag("svg-viewer"), color = MaterialTheme.colorScheme.background) {
            Column(Modifier.statusBarsPadding().navigationBarsPadding()) {
                HearthTopBar(opened.entry.name, onBack = onClose, backTag = "svg-viewer-close") {
                    IconButton(onClick = onShare, modifier = Modifier.testTag("svg-viewer-share")) {
                        Icon(painterResource(R.drawable.ic_share), stringResource(R.string.share))
                    }
                    IconButton(onClick = onDownload, modifier = Modifier.testTag("svg-viewer-download")) {
                        Icon(painterResource(R.drawable.ic_download), stringResource(R.string.download))
                    }
                }
                // A web view of its own per file: it never loads anew.
                page?.let { p ->
                    key(p) {
                        IsolatedPage(p, Modifier.fillMaxSize().padding(8.dp).testTag("svg-viewer-picture"), picture = true, zooms = true)
                    }
                }
            }
        }
    }
}
