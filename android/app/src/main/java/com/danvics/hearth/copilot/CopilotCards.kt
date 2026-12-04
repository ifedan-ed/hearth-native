@file:OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class, androidx.compose.material3.ExperimentalMaterial3Api::class)

package com.danvics.hearth.copilot

import android.annotation.SuppressLint
import android.graphics.BitmapFactory
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.danvics.hearth.R
import com.danvics.hearth.core.CopilotCard
import com.danvics.hearth.core.CopilotCardKind
import com.danvics.hearth.core.CopilotMade
import com.danvics.hearth.core.CopilotProposal
import com.danvics.hearth.ui.HearthTopBar
import com.danvics.hearth.ui.hearthColours
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

/** Hearth's link to a place in Files, which the app opens natively. */
fun filesLink(path: String): String = "/files/all" + path.split('/').joinToString("/") { android.net.Uri.encode(it) }

/**
 * One result of a turn (a figure, a page, a file, a presentation, report
 * or infographic): a card of its own, with no step line above it.
 * [onLink] opens a Hearth link (Show in Files).
 */
@Composable
fun ResultCard(card: CopilotCard, model: CopilotModel, onLink: (String) -> Unit) {
    Surface(Modifier.fillMaxWidth().testTag("copilot-card-${card.kind.name.lowercase()}"), shape = RoundedCornerShape(20.dp), color = hearthColours.fill) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            when (card.kind) {
                CopilotCardKind.PICTURE -> PictureBody(card, model)
                CopilotCardKind.PAGE -> PageBody(card, model)
                CopilotCardKind.FILE -> Head(card.title, listOf(card.detail, card.path).filter { it.isNotEmpty() }.joinToString(" · "))
                CopilotCardKind.MADE -> MadeBody(card, model)
            }
            // A figure or a made thing delivered into Files: where it is.
            if (card.path.isNotEmpty()) {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(onClick = { onLink(filesLink(card.path)) }, modifier = Modifier.testTag("copilot-show-in-files")) {
                        Text(stringResource(R.string.copilot_show_in_files))
                    }
                }
            }
        }
    }
}

@Composable
private fun Head(title: String, line: String) {
    Text(title, style = MaterialTheme.typography.titleMedium, maxLines = 2, overflow = TextOverflow.Ellipsis)
    if (line.isNotEmpty()) Text(line, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
}

/** A figure (its light or dark version for the theme) or a picture made. */
@Composable
private fun PictureBody(card: CopilotCard, model: CopilotModel) {
    val dark = isSystemInDarkTheme() && card.figure
    val bitmap by produceState<ImageBitmap?>(null, card.key, dark) {
        val path = model.picture(card.key, dark) ?: return@produceState
        value = withContext(Dispatchers.IO) { BitmapFactory.decodeFile(path)?.asImageBitmap() }
    }
    val ratio = if (card.width > 0u && card.height > 0u) card.width.toFloat() / card.height.toFloat() else 4f / 3f
    Box(Modifier.fillMaxWidth().aspectRatio(ratio).clip(RoundedCornerShape(12.dp))) {
        bitmap?.let { Image(it, card.title, Modifier.fillMaxSize(), contentScale = ContentScale.Fit) }
    }
    if (!card.figure) Text(card.title, style = MaterialTheme.typography.bodyMedium)
}

/** A page made: working in an isolated web view, Open and Download. */
@Composable
private fun PageBody(card: CopilotCard, model: CopilotModel) {
    Head(card.title, "")
    val html by produceState<String?>(null, card.key) { value = model.page(card.key) }
    var open by remember { mutableStateOf(false) }
    val resolver = LocalContext.current.contentResolver
    // Download: the system's save dialog, the page's HTML written there.
    val save = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("text/html")) { uri ->
        val page = html ?: return@rememberLauncherForActivityResult
        if (uri != null) runCatching { resolver.openOutputStream(uri)?.use { it.write(page.toByteArray()) } }
    }
    html?.let { IsolatedPage(it, Modifier.fillMaxWidth().height(320.dp).clip(RoundedCornerShape(12.dp))) }
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedButton(onClick = { open = true }, enabled = html != null, modifier = Modifier.testTag("copilot-page-open")) {
            Icon(painterResource(R.drawable.ic_open), null, Modifier.size(18.dp))
            Text(stringResource(R.string.open), Modifier.padding(start = 6.dp))
        }
        OutlinedButton(onClick = { save.launch("${card.title}.html") }, enabled = html != null) {
            Icon(painterResource(R.drawable.ic_download), null, Modifier.size(18.dp))
            Text(stringResource(R.string.copilot_download), Modifier.padding(start = 6.dp))
        }
    }
    val page = html
    if (open && page != null) {
        Dialog(onDismissRequest = { open = false }, properties = DialogProperties(usePlatformDefaultWidth = false)) {
            Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
                Column(Modifier.statusBarsPadding()) {
                    HearthTopBar(card.title, onBack = { open = false })
                    IsolatedPage(page, Modifier.fillMaxSize().testTag("copilot-page-full"))
                }
            }
        }
    }
}

/** A presentation, report or infographic: its title and how it stands,
 *  read again while Hearth builds it. */
@Composable
private fun MadeBody(card: CopilotCard, model: CopilotModel) {
    var made by remember { mutableStateOf<CopilotMade?>(null) }
    LaunchedEffect(card.key) {
        while (true) {
            made = model.made(card.made, card.key) ?: made
            if (made?.status != "building") break
            delay(3000)
        }
    }
    val state = when (made?.status) {
        "building" -> stringResource(R.string.copilot_building)
        "failed" -> stringResource(R.string.copilot_failed)
        "done" -> stringResource(R.string.copilot_ready)
        else -> ""
    }
    Head(made?.title?.ifEmpty { null } ?: card.title, state)
}

/**
 * A page the Copilot made, from its HTML string, in a web view of its own
 * with scripts on and nothing else: no network (every load refused), no
 * files, no session (its origin is nobody's, so no cookie of Hearth's is
 * sent or readable), no navigation away, no windows.
 */
@SuppressLint("SetJavaScriptEnabled")
@Composable
fun IsolatedPage(html: String, modifier: Modifier) {
    AndroidView(
        modifier = modifier,
        factory = { context ->
            WebView(context).apply {
                settings.javaScriptEnabled = true
                settings.blockNetworkLoads = true
                settings.allowFileAccess = false
                settings.allowContentAccess = false
                settings.domStorageEnabled = false
                settings.javaScriptCanOpenWindowsAutomatically = false
                settings.setSupportMultipleWindows(false)
                settings.setGeolocationEnabled(false)
                android.webkit.CookieManager.getInstance().setAcceptThirdPartyCookies(this, false)
                webViewClient = object : WebViewClient() {
                    override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) = true

                    override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
                        val scheme = request.url.scheme.orEmpty()
                        return if (scheme == "data" || scheme == "blob" || scheme == "about") null else REFUSED()
                    }
                }
                loadDataWithBaseURL(null, html, "text/html", "utf-8", null)
            }
        },
    )
}

/** The answer to any load a page tries: nothing. */
@Suppress("FunctionName")
private fun REFUSED() = WebResourceResponse("text/plain", "utf-8", 403, "Refused", emptyMap(), java.io.ByteArrayInputStream(ByteArray(0)))

/** A proposal (send this mail, add this event): its fields, and Confirm
 *  and Decline while it waits. */
@Composable
fun ProposalCard(p: CopilotProposal, enabled: Boolean, onDecide: (Boolean) -> Unit) {
    Surface(Modifier.fillMaxWidth().testTag("copilot-proposal"), shape = RoundedCornerShape(20.dp), color = hearthColours.fill) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(p.summary, style = MaterialTheme.typography.titleMedium)
            p.fields.forEach { f ->
                Column {
                    Text(f.label, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    Text(f.value, style = MaterialTheme.typography.bodyMedium)
                }
            }
            if (p.state == "pending") {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(onClick = { onDecide(true) }, enabled = enabled) { Text(stringResource(R.string.copilot_confirm)) }
                    OutlinedButton(onClick = { onDecide(false) }, enabled = enabled) { Text(stringResource(R.string.copilot_decline)) }
                }
            } else if (p.result.isNotEmpty()) {
                Text(p.result, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
    }
}
